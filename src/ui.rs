//! Fenêtre de Chope.

use crate::config::Config;
use crate::formats::{self, VideoInfo};
use crate::job::{self, Job, Kind, Request, Shared, Status};
use crate::history::{self, Entry};
use crate::{shell, tools};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

const ACCENT: egui::Color32 = egui::Color32::from_rgb(74, 158, 218);
const ERROR: egui::Color32 = egui::Color32::from_rgb(232, 110, 110);
const MUTED: egui::Color32 = egui::Color32::from_rgb(150, 156, 166);
const CARD: egui::Color32 = egui::Color32::from_rgb(36, 39, 46);
const BG: egui::Color32 = egui::Color32::from_rgb(29, 31, 36);

/// « Afficher dans le dossier » (Explorateur) / « Afficher dans le Finder ».
const SHOW_IN_FOLDER: &str = if cfg!(target_os = "macos") { "Afficher dans le Finder" } else { "Afficher dans le dossier" };

/// Résultat d'une analyse lancée pour choisir la résolution.
enum Analysis {
    Running,
    Ready { url: String, info: VideoInfo },
}

struct App {
    config: Config,
    url: String,
    message: Option<String>,
    jobs: Vec<Shared>,
    show_settings: bool,
    analysis: Option<Analysis>,
    rx: Receiver<Result<(String, VideoInfo), String>>,
    tx: Sender<Result<(String, VideoInfo), String>>,
    tab: Tab,
    history: Vec<Entry>,
    /// Nombre de téléchargements terminés déjà vus (pour relire l'historique).
    done_seen: usize,
}

#[derive(PartialEq)]
enum Tab {
    Current,
    History,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        setup_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        // Un lien déjà copié ? On le propose directement.
        let url = shell::clipboard_text().and_then(|t| tools::normalize_url(&t)).unwrap_or_default();
        App {
            config: Config::load(),
            url,
            message: None,
            jobs: Vec::new(),
            show_settings: false,
            analysis: None,
            rx,
            tx,
            tab: Tab::Current,
            history: history::load(),
            done_seen: 0,
        }
    }

    /// Dossier de destination ; demandé la première fois.
    fn destination(&mut self) -> Option<PathBuf> {
        if let Some(d) = self.config.download_dir.clone().filter(|d| d.is_dir()) {
            return Some(d);
        }
        self.choose_folder()
    }

    fn choose_folder(&mut self) -> Option<PathBuf> {
        let start = self.config.download_dir.clone().or_else(|| {
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join("Downloads"))
        });
        let mut dialog = rfd::FileDialog::new().set_title("Où enregistrer les téléchargements ?");
        if let Some(s) = start {
            dialog = dialog.set_directory(s);
        }
        let dir = dialog.pick_folder()?;
        self.config.download_dir = Some(dir.clone());
        if let Err(e) = self.config.save() {
            self.message = Some(format!("Impossible d'enregistrer les réglages : {e}"));
        }
        Some(dir)
    }

    fn start(&mut self, ctx: &egui::Context, kind: Kind, height: Option<u32>, info: Option<VideoInfo>, url: String) {
        let Some(dir) = self.destination() else { return };
        let job: Shared = Arc::new(Mutex::new(Job {
            url: url.clone(),
            kind,
            title: url.clone(),
            status: Status::Preparing("Démarrage…".into()),
        }));
        self.jobs.insert(0, job.clone());
        let req = Request { url, kind, dir, height, compat_h264: self.config.compat_h264, info, history: Some(history::default_path()) };
        let c = ctx.clone();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || c.request_repaint());
        std::thread::spawn(move || job::run(job, req, repaint));
        self.url.clear();
    }

    fn on_click(&mut self, ctx: &egui::Context, kind: Kind) {
        let Some(url) = tools::normalize_url(&self.url) else {
            self.message = Some("Colle d'abord un lien (il doit commencer par http:// ou https://).".into());
            return;
        };
        self.message = None;
        if kind == Kind::Video && self.config.ask_resolution {
            // Analyse d'abord pour proposer les résolutions disponibles.
            self.analysis = Some(Analysis::Running);
            let tx = self.tx.clone();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let r = tools::ensure(&|_| {}).and_then(|t| job::analyze(&t, &url)).map(|i| (url, i));
                let _ = tx.send(r);
                c.request_repaint();
            });
        } else {
            self.start(ctx, kind, None, None, url);
        }
    }

    fn poll_analysis(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            match r {
                Ok((url, info)) => self.analysis = Some(Analysis::Ready { url, info }),
                Err(e) => {
                    self.analysis = None;
                    self.message = Some(e);
                }
            }
        }
    }

    fn resolution_window(&mut self, ctx: &egui::Context) {
        let Some(a) = &self.analysis else { return };
        let mut close = false;
        let mut chosen: Option<(String, VideoInfo, Option<u32>)> = None;
        egui::Window::new("Choisir la résolution")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| match a {
                Analysis::Running => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Analyse du lien…");
                    });
                    if ui.button("Annuler").clicked() {
                        close = true;
                    }
                }
                Analysis::Ready { url, info } => {
                    ui.label(egui::RichText::new(&info.title).strong());
                    ui.add_space(6.0);
                    let hs = formats::heights(info);
                    if hs.is_empty() {
                        ui.label("Ce site ne détaille pas les résolutions : la meilleure sera prise.");
                        if ui.button("Télécharger").clicked() {
                            chosen = Some((url.clone(), info.clone(), None));
                        }
                    }
                    for h in hs {
                        let label = match h {
                            2160.. => format!("{h}p  (4K)"),
                            1440 => format!("{h}p  (2K)"),
                            1080 => format!("{h}p  (Full HD)"),
                            720 => format!("{h}p  (HD)"),
                            _ => format!("{h}p"),
                        };
                        if ui.add_sized([240.0, 30.0], egui::Button::new(label)).clicked() {
                            chosen = Some((url.clone(), info.clone(), Some(h)));
                        }
                    }
                    ui.add_space(4.0);
                    if ui.button("Annuler").clicked() {
                        close = true;
                    }
                }
            });
        if let Some((url, info, h)) = chosen {
            self.analysis = None;
            self.start(ctx, Kind::Video, h, Some(info), url);
        } else if close {
            self.analysis = None;
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.label(egui::RichText::new("Réglages").size(16.0).strong());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Dossier :");
                let d = self.config.download_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_else(|| "demandé au premier téléchargement".into());
                ui.label(egui::RichText::new(d).color(MUTED));
                if ui.button("Changer").clicked() {
                    self.choose_folder();
                }
            });
            if ui.checkbox(&mut self.config.ask_resolution, "Me demander la résolution (sinon : toujours la meilleure)").changed() {
                let _ = self.config.save();
            }
            ui.add_space(4.0);
            ui.label("Format des vidéos :");
            let mut changed = ui
                .radio_value(&mut self.config.compat_h264, false, "Qualité maximale — format d'origine (AV1/VP9), fichiers plus légers")
                .changed();
            changed |= ui
                .radio_value(&mut self.config.compat_h264, true, "Compatible partout — H.264 (convertit si besoin ; en 4K, fichiers ≈ 3× plus lourds)")
                .changed();
            if changed {
                let _ = self.config.save();
            }
        });
    }

    /// Affiche un téléchargement ; renvoie l'action demandée.
    fn job_card(ui: &mut egui::Ui, job: &Shared) -> CardAction {
        let j = job.lock().unwrap().clone();
        let mut action = CardAction::None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let badge = if j.kind == Kind::Video { "VIDÉO" } else { "AUDIO" };
                ui.label(egui::RichText::new(badge).size(11.0).color(ACCENT).strong());
                ui.add(egui::Label::new(egui::RichText::new(&j.title).size(14.0)).truncate());
            });
            match &j.status {
                Status::Preparing(m) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(m).color(MUTED));
                    });
                }
                Status::Downloading { percent, speed, eta } => {
                    ui.add(egui::ProgressBar::new(percent / 100.0).fill(ACCENT).text(format!("{percent:.0} %")));
                    let mut info = vec![];
                    if !speed.is_empty() {
                        info.push(speed.clone());
                    }
                    if !eta.is_empty() {
                        info.push(format!("reste {eta}"));
                    }
                    ui.label(egui::RichText::new(info.join(" · ")).size(12.0).color(MUTED));
                }
                Status::Converting(f) => {
                    ui.add(egui::ProgressBar::new(*f).fill(ACCENT).text(format!("Conversion H.264… {:.0} %", f * 100.0)));
                }
                Status::Done(path) => {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Terminé").color(ACCENT));
                        ui.label(egui::RichText::new(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).size(12.0).color(MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Retirer").clicked() {
                                action = CardAction::Remove;
                            }
                            if ui.small_button(SHOW_IN_FOLDER).clicked() {
                                shell::show_in_folder(path);
                            }
                            if ui.small_button("Ouvrir").clicked() {
                                shell::open(path);
                            }
                        });
                    });
                }
                Status::Failed(e) => {
                    ui.horizontal(|ui| {
                        ui.colored_label(ERROR, e);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Retirer").clicked() {
                                action = CardAction::Remove;
                            }
                            if ui.small_button("Réessayer").clicked() {
                                action = CardAction::Retry(j.url.clone());
                            }
                        });
                    });
                }
            }
        });
        action
    }
}

enum CardAction {
    None,
    Remove,
    Retry(String),
}

/// Ce que l'on peut faire depuis une ligne d'historique.
enum HistoryAction {
    None,
    Redownload(String),
}

fn history_card(ui: &mut egui::Ui, e: &Entry) -> HistoryAction {
    let mut action = HistoryAction::None;
    let exists = e.file.exists();
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let badge = if e.kind == "video" { "VIDÉO" } else { "AUDIO" };
            ui.label(egui::RichText::new(badge).size(11.0).color(ACCENT).strong());
            ui.add(egui::Label::new(egui::RichText::new(&e.title).size(14.0)).truncate());
        });
        ui.horizontal(|ui| {
            let state = if exists { String::new() } else { " · fichier supprimé".into() };
            ui.label(egui::RichText::new(format!("{}{state}", e.date)).size(12.0).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Retélécharger").clicked() {
                    action = HistoryAction::Redownload(e.url.clone());
                }
                if ui.small_button("Copier le lien").clicked() {
                    ui.ctx().copy_text(e.url.clone());
                }
                if exists {
                    if ui.small_button(SHOW_IN_FOLDER).clicked() {
                        shell::show_in_folder(&e.file);
                    }
                    if ui.small_button("Ouvrir").clicked() {
                        shell::open(&e.file);
                    }
                }
            });
        });
    });
    action
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(CARD).corner_radius(8.0).inner_margin(14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    ui.add_space(6.0);
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_analysis();
        // Un téléchargement vient de finir : l'historique a changé.
        let done = self.jobs.iter().filter(|j| matches!(j.lock().unwrap().status, Status::Done(_))).count();
        if done != self.done_seen {
            self.done_seen = done;
            self.history = history::load();
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(24, 20)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Chope").size(24.0).strong());
                    ui.label(egui::RichText::new("vidéos et musiques depuis un lien").color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.show_settings { "Fermer les réglages" } else { "Réglages" };
                        if ui.button(label).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                    });
                });
                ui.add_space(8.0);

                // Lien + boutons.
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut self.url)
                                .hint_text("Colle un lien : YouTube, Instagram, X, TikTok, Twitch…")
                                .font(egui::FontId::proportional(15.0))
                                .desired_width(ui.available_width() - 90.0),
                        );
                        if ui.add_sized([80.0, 26.0], egui::Button::new("Coller")).clicked() {
                            if let Some(t) = shell::clipboard_text() {
                                self.url = t.trim().to_string();
                            }
                        }
                        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.on_click(&ctx, Kind::Video);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 10.0) / 2.0;
                        let video = egui::Button::new(egui::RichText::new("Vidéo").size(17.0).strong().color(egui::Color32::WHITE)).fill(ACCENT);
                        if ui.add_sized([w, 44.0], video).clicked() {
                            self.on_click(&ctx, Kind::Video);
                        }
                        let audio = egui::Button::new(egui::RichText::new("Audio (MP3)").size(17.0).strong());
                        if ui.add_sized([w, 44.0], audio).clicked() {
                            self.on_click(&ctx, Kind::Audio);
                        }
                    });
                    if let Some(m) = &self.message {
                        ui.colored_label(ERROR, m);
                    }
                });

                if self.show_settings {
                    self.settings(ui);
                }

                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Current, format!("Téléchargements ({})", self.jobs.len()));
                    ui.selectable_value(&mut self.tab, Tab::History, format!("Historique ({})", self.history.len()));
                });
                ui.add_space(4.0);

                if self.tab == Tab::History {
                    if self.history.is_empty() {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            ui.label(egui::RichText::new("Rien pour l'instant : chaque téléchargement réussi sera noté ici.").color(MUTED));
                        });
                    } else {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            let mut again = None;
                            for e in &self.history {
                                if let HistoryAction::Redownload(url) = history_card(ui, e) {
                                    again = Some(url);
                                }
                            }
                            if let Some(url) = again {
                                // Le lien revient dans le champ : un clic sur Vidéo ou Audio suffit.
                                self.url = url;
                                self.tab = Tab::Current;
                            }
                        });
                    }
                } else if self.jobs.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Tes téléchargements apparaîtront ici.").color(MUTED));
                    });
                } else {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        let mut remove = None;
                        for (i, job) in self.jobs.iter().enumerate() {
                            match App::job_card(ui, job) {
                                CardAction::Remove => remove = Some(i),
                                CardAction::Retry(url) => {
                                    // Le lien revient dans le champ : il suffit de recliquer.
                                    self.url = url;
                                    remove = Some(i);
                                }
                                CardAction::None => {}
                            }
                        }
                        if let Some(i) = remove {
                            self.jobs.remove(i);
                        }
                    });
                }
            });
        self.resolution_window(&ctx);
    }
}

fn setup_style(ctx: &egui::Context) {
    // Toujours sombre, même si le système est en mode clair (sinon egui suit le système).
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.visuals.selection.bg_fill = ACCENT;
        s.visuals.hyperlink_color = ACCENT;
    });
}

pub fn run() {
    let icon = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok().map(|i| {
        let i = i.to_rgba8();
        egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Chope")
        .with_inner_size([760.0, 600.0])
        .with_min_inner_size([560.0, 420.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let _ = eframe::run_native("Chope", options, Box::new(|cc| Ok(Box::new(App::new(cc)))));
}
