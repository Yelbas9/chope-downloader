//! Un téléchargement : analyse, téléchargement, conversion éventuelle.

use crate::formats::{self, Plan, VideoInfo};
use crate::progress::{self, Line};
use crate::tools::{self, Tools};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Preparing(String),
    Downloading { percent: f32, speed: String, eta: String },
    Converting(f32),
    Done(PathBuf),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Job {
    pub url: String,
    pub kind: Kind,
    pub title: String,
    pub status: Status,
}

pub type Shared = Arc<Mutex<Job>>;

/// Ce que l'interface fournit pour lancer un téléchargement.
#[derive(Clone, Debug)]
pub struct Request {
    pub url: String,
    pub kind: Kind,
    pub dir: PathBuf,
    /// Résolution voulue (None = la meilleure).
    pub height: Option<u32>,
    pub compat_h264: bool,
    /// Analyse déjà faite (choix de la résolution).
    pub info: Option<VideoInfo>,
    /// Fichier d'historique où noter le téléchargement réussi (None = rien).
    pub history: Option<PathBuf>,
}

const OUTPUT_TEMPLATE: &str = "%(title).150B [%(id)s].%(ext)s";

fn s(v: &str) -> String {
    v.to_string()
}

/// Arguments yt-dlp pour un téléchargement (sans les options communes de `tools`).
pub fn download_args(kind: Kind, plan: Option<&Plan>, dir: &Path, url: &str) -> Vec<String> {
    let mut a = vec![
        s("--newline"),
        // `--print` rend yt-dlp silencieux : `--progress` garde la progression.
        s("--progress"),
        s("--no-simulate"),
        s("--no-mtime"),
        s("--progress-template"),
        s(progress::PROGRESS_TEMPLATE),
        s("--print"),
        s(progress::TITLE_TEMPLATE),
        s("--print"),
        s(progress::FILE_TEMPLATE),
        s("-P"),
        dir.to_string_lossy().into_owned(),
        s("-o"),
        s(OUTPUT_TEMPLATE),
    ];
    match kind {
        Kind::Video => {
            let selector = plan.map(|p| p.selector.clone()).unwrap_or_else(|| s("bv*+ba/b"));
            a.extend([s("-f"), selector, s("--merge-output-format"), s("mp4"), s("--remux-video"), s("mp4")]);
        }
        Kind::Audio => {
            a.extend([
                s("-f"),
                s("ba/b"),
                s("-x"),
                s("--audio-format"),
                s("mp3"),
                s("--audio-quality"),
                s("0"),
                s("--embed-thumbnail"),
                s("--embed-metadata"),
            ]);
        }
    }
    a.push(url.to_string());
    a
}

/// Arguments ffmpeg pour convertir en H.264 (carte graphique — NVIDIA sous Windows,
/// puce Apple sur Mac — ou processeur).
pub fn h264_args(input: &Path, output: &Path, gpu: bool) -> Vec<String> {
    let mut a = vec![s("-hide_banner"), s("-y"), s("-i"), input.to_string_lossy().into_owned()];
    if gpu && cfg!(target_os = "macos") {
        a.extend([s("-c:v"), s("h264_videotoolbox"), s("-q:v"), s("65")]);
    } else if gpu {
        a.extend([s("-c:v"), s("h264_nvenc"), s("-preset"), s("p1"), s("-tune"), s("hq"), s("-rc"), s("vbr"), s("-cq"), s("21"), s("-b:v"), s("0")]);
    } else {
        a.extend([s("-c:v"), s("libx264"), s("-preset"), s("veryfast"), s("-crf"), s("20")]);
    }
    a.extend([
        s("-pix_fmt"),
        s("yuv420p"),
        s("-c:a"),
        s("aac"),
        s("-b:a"),
        s("192k"),
        s("-movflags"),
        s("+faststart"),
        s("-progress"),
        s("pipe:1"),
        s("-nostats"),
        output.to_string_lossy().into_owned(),
    ]);
    a
}

/// Nom final après conversion (même nom, extension .mp4).
pub fn converted_path(p: &Path) -> PathBuf {
    p.with_extension("mp4")
}

/// Fichier temporaire de conversion, à côté du fichier final.
pub fn temp_path(p: &Path) -> PathBuf {
    p.with_extension("h264-temp.mp4")
}

fn set(job: &Shared, status: Status, repaint: &dyn Fn()) {
    if let Ok(mut j) = job.lock() {
        j.status = status;
    }
    repaint();
}

/// Analyse un lien (titre, formats disponibles).
pub fn analyze(t: &Tools, url: &str) -> Result<VideoInfo, String> {
    let out = tools::ytdlp_command(t)
        .arg("-J")
        .arg(url)
        .output()
        .map_err(|e| format!("Lancement de yt-dlp impossible : {e}"))?;
    if !out.status.success() {
        return Err(tools::friendly_error(&String::from_utf8_lossy(&out.stderr)));
    }
    formats::parse_info(&String::from_utf8_lossy(&out.stdout))
}

/// Exécute un téléchargement complet (à lancer dans un thread).
pub fn run(job: Shared, req: Request, repaint: Arc<dyn Fn() + Send + Sync>) {
    let rp = repaint.as_ref();
    let result = (|| -> Result<PathBuf, String> {
        let t = tools::ensure(&|m| set(&job, Status::Preparing(m.to_string()), rp))?;

        // Vidéo : analyse pour connaître le titre, les résolutions et l'H.264 disponible.
        let mut info = req.info.clone();
        if req.kind == Kind::Video && info.is_none() {
            set(&job, Status::Preparing("Analyse du lien…".into()), rp);
            info = Some(analyze(&t, &req.url)?);
        }
        if let Some(i) = &info {
            if let Ok(mut j) = job.lock() {
                j.title = i.title.clone();
            }
        }
        let plan = info.as_ref().map(|i| formats::video_plan(i, req.height, req.compat_h264));

        set(&job, Status::Downloading { percent: 0.0, speed: String::new(), eta: String::new() }, rp);
        let mut child = tools::ytdlp_command(&t)
            .args(download_args(req.kind, plan.as_ref(), &req.dir, &req.url))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Lancement de yt-dlp impossible : {e}"))?;

        // La sortie d'erreur est lue à part pour ne pas bloquer yt-dlp.
        let stderr = child.stderr.take().unwrap();
        let err_tail = Arc::new(Mutex::new(String::new()));
        let tail = err_tail.clone();
        let err_thread = std::thread::spawn(move || {
            progress::for_each_line(stderr, |line| {
                let mut t = tail.lock().unwrap();
                t.push_str(&line);
                t.push('\n');
                if t.len() > 8000 {
                    // On garde la fin, en coupant entre deux caractères.
                    let mut cut = t.len() - 4000;
                    while !t.is_char_boundary(cut) {
                        cut += 1;
                    }
                    *t = t[cut..].to_string();
                }
            });
        });

        let mut file: Option<PathBuf> = None;
        progress::for_each_line(child.stdout.take().unwrap(), |line| {
            match progress::parse_line(&line) {
                Line::Download { percent, speed, eta } => set(&job, Status::Downloading { percent, speed, eta }, rp),
                Line::Title(title) => {
                    if let Ok(mut j) = job.lock() {
                        j.title = title;
                    }
                    rp();
                }
                Line::File(f) => file = Some(PathBuf::from(f)),
                Line::Other => {}
            }
        });
        let status = child.wait().map_err(|e| e.to_string())?;
        let _ = err_thread.join();
        if !status.success() {
            return Err(tools::friendly_error(&err_tail.lock().unwrap()));
        }
        let file = file.ok_or("Le fichier téléchargé est introuvable.")?;

        if plan.as_ref().is_some_and(|p| p.reencode_h264) {
            let duration = info.as_ref().and_then(|i| i.duration).unwrap_or(0.0);
            return convert_h264(&t, &job, &file, duration, rp);
        }
        Ok(file)
    })();
    match result {
        Ok(path) => {
            if let Some(h) = &req.history {
                let title = job.lock().map(|j| j.title.clone()).unwrap_or_default();
                let kind = if req.kind == Kind::Video { "video" } else { "audio" };
                let entry = crate::history::Entry {
                    title,
                    url: req.url.clone(),
                    kind: kind.into(),
                    file: path.clone(),
                    date: crate::history::local_date(),
                };
                let _ = crate::history::append_to(h, entry);
            }
            set(&job, Status::Done(path), rp)
        }
        Err(e) => set(&job, Status::Failed(e), rp),
    }
}

/// Convertit en H.264 : carte graphique d'abord, processeur si elle échoue.
fn convert_h264(t: &Tools, job: &Shared, file: &Path, duration: f64, rp: &dyn Fn()) -> Result<PathBuf, String> {
    let tmp = temp_path(file);
    for gpu in [true, false] {
        set(job, Status::Converting(0.0), rp);
        let mut child = tools::ffmpeg_command(t)
            .args(h264_args(file, &tmp, gpu))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Lancement de ffmpeg impossible : {e}"))?;
        progress::for_each_line(child.stdout.take().unwrap(), |line| {
            if let Some(f) = progress::ffmpeg_fraction(&line, duration) {
                set(job, Status::Converting(f), rp);
            }
        });
        if child.wait().map(|s| s.success()).unwrap_or(false) {
            let dest = converted_path(file);
            let _ = std::fs::remove_file(file);
            std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
            return Ok(dest);
        }
        let _ = std::fs::remove_file(&tmp);
    }
    Err("La conversion en H.264 a échoué (la vidéo d'origine est conservée).".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_pair(args: &[String], a: &str, b: &str) -> bool {
        args.windows(2).any(|w| w[0] == a && w[1] == b)
    }

    #[test]
    fn video_args_merge_into_mp4() {
        let plan = Plan { selector: "bv*+ba/b".into(), reencode_h264: false };
        let a = download_args(Kind::Video, Some(&plan), Path::new(r"D:\Vidéos"), "https://x/y");
        assert!(has_pair(&a, "-f", "bv*+ba/b"));
        assert!(has_pair(&a, "--merge-output-format", "mp4"));
        assert!(has_pair(&a, "--remux-video", "mp4"));
        assert!(has_pair(&a, "-P", r"D:\Vidéos"));
        assert_eq!(a.last().unwrap(), "https://x/y");
        assert!(!a.contains(&"-x".to_string()));
    }

    #[test]
    fn audio_args_extract_best_mp3() {
        let a = download_args(Kind::Audio, None, Path::new("C:\\M"), "https://x/y");
        assert!(has_pair(&a, "-f", "ba/b"));
        assert!(a.contains(&"-x".to_string()));
        assert!(has_pair(&a, "--audio-format", "mp3"));
        assert!(has_pair(&a, "--audio-quality", "0"));
        assert!(a.contains(&"--embed-thumbnail".to_string()));
    }

    #[test]
    fn args_report_progress_title_and_file() {
        let a = download_args(Kind::Audio, None, Path::new("C:\\M"), "u");
        assert!(a.contains(&"--newline".to_string()));
        // `--print` rend yt-dlp silencieux : sans `--progress`, aucune progression.
        assert!(a.contains(&"--progress".to_string()));
        assert!(has_pair(&a, "--progress-template", crate::progress::PROGRESS_TEMPLATE));
        assert!(has_pair(&a, "--print", crate::progress::FILE_TEMPLATE));
        assert!(has_pair(&a, "--print", crate::progress::TITLE_TEMPLATE));
        assert!(a.contains(&"--no-simulate".to_string()));
    }

    #[test]
    fn h264_args_gpu_and_cpu() {
        let gpu = h264_args(Path::new("a.mp4"), Path::new("b.mp4"), true);
        if cfg!(target_os = "macos") {
            assert!(has_pair(&gpu, "-c:v", "h264_videotoolbox"));
        } else {
            assert!(has_pair(&gpu, "-c:v", "h264_nvenc"));
            assert!(has_pair(&gpu, "-preset", "p1"));
        }
        let cpu = h264_args(Path::new("a.mp4"), Path::new("b.mp4"), false);
        assert!(has_pair(&cpu, "-c:v", "libx264"));
        for a in [&gpu, &cpu] {
            assert!(has_pair(a, "-c:a", "aac"));
            assert!(has_pair(a, "-progress", "pipe:1"));
            assert_eq!(a.last().unwrap(), "b.mp4");
        }
    }

    /// Lance un vrai téléchargement (réseau) dans un dossier temporaire.
    fn real_run(kind: Kind, compat: bool) -> (Status, String, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let job: Shared = Arc::new(Mutex::new(Job { url: String::new(), kind, title: String::new(), status: Status::Preparing(String::new()) }));
        let req = Request {
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".into(),
            kind,
            dir: dir.path().to_path_buf(),
            height: None,
            compat_h264: compat,
            info: None,
            history: Some(dir.path().join("historique.json")),
        };
        run(job.clone(), req, Arc::new(|| {}));
        let j = job.lock().unwrap().clone();
        (j.status, j.title, dir)
    }

    fn probe(path: &Path, stream: &str) -> String {
        let out = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", stream, "-show_entries", "stream=codec_name", "-of", "csv=p=0"])
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    #[ignore = "réseau : cargo test -- --ignored"]
    fn real_video_download_is_mp4() {
        let (status, title, _dir) = real_run(Kind::Video, false);
        let Status::Done(path) = status else { panic!("{status:?}") };
        assert_eq!(title, "Me at the zoo");
        assert_eq!(path.extension().unwrap(), "mp4");
        assert!(!probe(&path, "v:0").is_empty() && !probe(&path, "a:0").is_empty());
    }

    #[test]
    #[ignore = "réseau : cargo test -- --ignored"]
    fn real_audio_download_is_mp3() {
        let (status, title, dir) = real_run(Kind::Audio, false);
        let Status::Done(path) = status else { panic!("{status:?}") };
        assert_eq!(path.extension().unwrap(), "mp3");
        assert_eq!(probe(&path, "a:0"), "mp3");
        // Le téléchargement réussi est noté dans l'historique.
        let h = crate::history::load_from(&dir.path().join("historique.json"));
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].title.as_str(), h[0].kind.as_str(), &h[0].file), (title.as_str(), "audio", &path));
    }

    #[test]
    #[ignore = "réseau : cargo test -- --ignored"]
    fn real_compat_download_is_h264() {
        let (status, _, _dir) = real_run(Kind::Video, true);
        let Status::Done(path) = status else { panic!("{status:?}") };
        assert_eq!(probe(&path, "v:0"), "h264");
    }

    #[test]
    #[ignore = "réseau : cargo test -- --ignored"]
    fn real_accented_title_downloads() {
        // Bug « [Errno 22] Invalid argument » : titre avec « ç » et « ??? ».
        let dir = tempfile::tempdir().unwrap();
        let job: Shared = Arc::new(Mutex::new(Job { url: String::new(), kind: Kind::Audio, title: String::new(), status: Status::Preparing(String::new()) }));
        let req = Request { url: "https://www.youtube.com/watch?v=GrdgxtPN_eg".into(), kind: Kind::Audio, dir: dir.path().into(), height: None, compat_h264: false, info: None, history: None };
        run(job.clone(), req, Arc::new(|| {}));
        let j = job.lock().unwrap().clone();
        let Status::Done(path) = j.status else { panic!("{:?}", j.status) };
        assert!(j.title.contains("reçoit"), "{}", j.title);
        assert!(path.exists(), "{}", path.display());
    }

    #[test]
    #[ignore = "réseau : cargo test -- --ignored"]
    fn real_progress_moves_during_download() {
        let dir = tempfile::tempdir().unwrap();
        let job: Shared = Arc::new(Mutex::new(Job { url: String::new(), kind: Kind::Audio, title: String::new(), status: Status::Preparing(String::new()) }));
        let seen = Arc::new(Mutex::new(Vec::<f32>::new()));
        let (j2, s2) = (job.clone(), seen.clone());
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Status::Downloading { percent, .. } = j2.lock().unwrap().status {
                s2.lock().unwrap().push(percent);
            }
        });
        let req = Request { url: "https://www.youtube.com/watch?v=GrdgxtPN_eg".into(), kind: Kind::Audio, dir: dir.path().into(), height: None, compat_h264: false, info: None, history: None };
        run(job.clone(), req, repaint);
        let seen = seen.lock().unwrap();
        assert!(seen.iter().any(|p| *p > 0.0 && *p < 100.0), "progression vue : {seen:?}");
    }

    #[test]
    #[ignore = "réseau : cargo test -- --ignored"]
    fn real_bad_link_gives_readable_error() {
        let dir = tempfile::tempdir().unwrap();
        let job: Shared = Arc::new(Mutex::new(Job { url: String::new(), kind: Kind::Video, title: String::new(), status: Status::Preparing(String::new()) }));
        let req = Request { url: "https://exemple.invalid/rien".into(), kind: Kind::Video, dir: dir.path().into(), height: None, compat_h264: false, info: None, history: None };
        run(job.clone(), req, Arc::new(|| {}));
        let Status::Failed(msg) = job.lock().unwrap().status.clone() else { panic!() };
        assert!(!msg.is_empty() && !msg.contains("Traceback"), "{msg}");
    }

    #[test]
    fn converted_file_keeps_name_with_mp4() {
        assert_eq!(converted_path(Path::new(r"D:\V\Clip [id].webm")), PathBuf::from(r"D:\V\Clip [id].mp4"));
        assert_eq!(temp_path(Path::new(r"D:\V\Clip [id].mp4")), PathBuf::from(r"D:\V\Clip [id].h264-temp.mp4"));
    }
}
