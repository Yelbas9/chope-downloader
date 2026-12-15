//! Outils externes (yt-dlp, ffmpeg, moteur JavaScript) et messages d'erreur.

use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Pas de fenêtre de console pour les outils lancés.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Nom de fichier d'un exécutable (`ffmpeg` → `ffmpeg.exe` sous Windows).
pub fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

pub const UNSUPPORTED: &str = "Ce lien n'est pas pris en charge.";
pub const PRIVATE: &str = "Cette vidéo est privée.";
pub const LOGIN: &str = "Ce contenu demande d'être connecté au site (comptes privés non pris en charge).";
pub const UNAVAILABLE: &str = "Cette vidéo n'est pas disponible (supprimée ou bloquée dans ton pays).";
pub const OFFLINE: &str = "Pas de connexion internet, ou le site ne répond pas.";

/// Lien collé → adresse complète, ou None si ce n'est pas un lien.
pub fn normalize_url(s: &str) -> Option<String> {
    let s = s.trim();
    if s.starts_with("http://") || s.starts_with("https://") {
        Some(s.to_string())
    } else if s.starts_with("www.") {
        Some(format!("https://{s}"))
    } else {
        None
    }
}

/// Traduit la fin de la sortie d'erreur de yt-dlp en message lisible.
pub fn friendly_error(stderr_tail: &str) -> String {
    let low = stderr_tail.to_lowercase();
    if low.contains("unsupported url") {
        UNSUPPORTED.into()
    } else if low.contains("private video") || low.contains("this video is private") {
        PRIVATE.into()
    } else if low.contains("login required") || low.contains("sign in to confirm") || low.contains("--cookies") {
        LOGIN.into()
    } else if low.contains("video unavailable") || low.contains("not available in your country") {
        UNAVAILABLE.into()
    } else if low.contains("getaddrinfo") || low.contains("unable to download webpage") || low.contains("timed out") {
        OFFLINE.into()
    } else if let Some(line) = stderr_tail.lines().rev().find(|l| l.starts_with("ERROR:")) {
        format!("Erreur : {}", line.trim_start_matches("ERROR:").trim())
    } else {
        "Le téléchargement a échoué.".into()
    }
}

/// Cherche un exécutable dans une liste de dossiers façon PATH.
pub fn find_in(path_var: &OsStr, exe: &str) -> Option<PathBuf> {
    std::env::split_paths(path_var).map(|d| d.join(exe)).find(|p| p.is_file())
}

#[cfg(windows)]
fn find_in_path(exe: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| find_in(&p, exe))
}

/// Lancée depuis le Finder, l'appli n'a pas le PATH du Terminal : on ajoute Homebrew.
#[cfg(target_os = "macos")]
fn find_in_path(exe: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    find_in(&std::env::join_paths(dirs).ok()?, exe)
}

/// `%LOCALAPPDATA%\Chope\bin` (créé si absent).
#[cfg(windows)]
pub fn bin_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join("Chope").join("bin");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// `~/Library/Application Support/Chope/bin` (créé si absent).
#[cfg(target_os = "macos")]
pub fn bin_dir() -> PathBuf {
    let d = crate::config::data_dir().join("bin");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Rend un outil téléchargé exécutable (rien à faire sous Windows).
fn make_executable(_p: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(_p, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent("Chope/0.1")
        .build()
        .into()
}

fn download_to(url: &str, dest: &Path) -> Result<(), String> {
    let part = dest.with_extension("part");
    let r = (|| {
        let mut resp = agent().get(url).call().map_err(|e| format!("Téléchargement de l'outil impossible : {e}"))?;
        let mut reader = resp.body_mut().as_reader();
        let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        std::io::copy(&mut reader, &mut f).map_err(|e| e.to_string())?;
        drop(f);
        std::fs::rename(&part, dest).map_err(|e| e.to_string())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

/// Extrait de l'archive zip `zip_url` les fichiers dont le nom finit par l'un de `names`.
fn fetch_from_zip(zip_url: &str, names: &[&str]) -> Result<(), String> {
    let tmp = bin_dir().join("archive.zip");
    download_to(zip_url, &tmp)?;
    let r = (|| {
        let f = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().replace('\\', "/");
            if let Some(n) = names.iter().find(|n| name.ends_with(&format!("/{n}")) || name == **n) {
                let dest = bin_dir().join(n);
                let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                make_executable(&dest)?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    r
}

fn hidden(cmd: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(cmd);
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// Chemins des outils prêts à l'emploi.
#[derive(Clone, Debug)]
pub struct Tools {
    pub ytdlp: PathBuf,
    pub ffmpeg_dir: PathBuf,
    pub js_runtime: String,
}

impl Tools {
    pub fn ffmpeg(&self) -> PathBuf {
        self.ffmpeg_dir.join(exe("ffmpeg"))
    }
}

/// Met yt-dlp à jour au plus une fois par jour (les sites changent souvent).
fn update_if_due(ytdlp: &Path) {
    let stamp = bin_dir().join("derniere-maj.txt");
    let due = std::fs::metadata(&stamp)
        .and_then(|m| m.modified())
        .map(|t| t.elapsed().unwrap_or_default() > std::time::Duration::from_secs(24 * 3600))
        .unwrap_or(true);
    if due {
        let _ = hidden(ytdlp).arg("-U").output();
        let _ = std::fs::write(&stamp, b"");
    }
}

/// Prépare yt-dlp, ffmpeg et le moteur JavaScript (téléchargés si besoin).
/// `step` reçoit un message à afficher pendant la préparation.
/// Adresses de téléchargement des outils pour ce système.
#[cfg(windows)]
mod urls {
    pub const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
    pub const FFMPEG_ZIPS: &[&str] = &["https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip"];
    pub const DENO_ZIP: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod urls {
    pub const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
    pub const FFMPEG_ZIPS: &[&str] = &[
        "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip",
        "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffprobe.zip",
    ];
    pub const DENO_ZIP: &str = "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-apple-darwin.zip";
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
mod urls {
    pub const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
    pub const FFMPEG_ZIPS: &[&str] = &[
        "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip",
        "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffprobe.zip",
    ];
    pub const DENO_ZIP: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-apple-darwin.zip";
}

pub fn ensure(step: &dyn Fn(&str)) -> Result<Tools, String> {
    let ytdlp = bin_dir().join(exe("yt-dlp"));
    if !ytdlp.is_file() {
        step("Installation du moteur de téléchargement…");
        download_to(urls::YTDLP, &ytdlp)?;
        make_executable(&ytdlp)?;
        let _ = std::fs::write(bin_dir().join("derniere-maj.txt"), b"");
    } else {
        step("Vérification des mises à jour…");
        update_if_due(&ytdlp);
    }

    let (ffmpeg, ffprobe) = (exe("ffmpeg"), exe("ffprobe"));
    let ffmpeg_dir = match find_in_path(&ffmpeg).and_then(|p| p.parent().map(Path::to_path_buf)) {
        Some(d) if d.join(&ffprobe).is_file() => d,
        _ if bin_dir().join(&ffmpeg).is_file() && bin_dir().join(&ffprobe).is_file() => bin_dir(),
        _ => {
            step("Installation de ffmpeg (une seule fois, ≈ 100 Mo)…");
            for zip in urls::FFMPEG_ZIPS {
                fetch_from_zip(zip, &[&ffmpeg, &ffprobe])?;
            }
            bin_dir()
        }
    };

    // Chemin complet : sur Mac, yt-dlp lancé depuis le Finder ne trouverait pas node.
    let js_runtime = if let Some(node) = find_in_path(&exe("node")) {
        format!("node:{}", node.display())
    } else {
        let deno = bin_dir().join(exe("deno"));
        if !deno.is_file() {
            step("Installation du moteur JavaScript (une seule fois)…");
            fetch_from_zip(urls::DENO_ZIP, &[&exe("deno")])?;
        }
        format!("deno:{}", deno.display())
    };
    Ok(Tools { ytdlp, ffmpeg_dir, js_runtime })
}

/// Commande yt-dlp sans fenêtre, avec les options communes.
pub fn ytdlp_command(t: &Tools) -> Command {
    let mut c = hidden(&t.ytdlp);
    // Sortie en UTF-8 : sinon les accents arrivent dans l'ancien encodage de Windows.
    c.arg("--encoding").arg("utf-8").arg("--no-playlist")
        .arg("--no-colors")
        .arg("--js-runtimes")
        .arg(&t.js_runtime)
        .arg("--ffmpeg-location")
        .arg(&t.ffmpeg_dir);
    c
}

/// Commande ffmpeg sans fenêtre.
pub fn ffmpeg_command(t: &Tools) -> Command {
    hidden(&t.ffmpeg())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_recognized_and_normalized() {
        assert_eq!(normalize_url("  https://youtu.be/abc  ").as_deref(), Some("https://youtu.be/abc"));
        assert_eq!(normalize_url("www.instagram.com/reel/x").as_deref(), Some("https://www.instagram.com/reel/x"));
        assert_eq!(normalize_url("bonjour"), None);
        assert_eq!(normalize_url(""), None);
    }

    #[test]
    fn errors_become_readable() {
        assert_eq!(friendly_error("ERROR: Unsupported URL: https://exemple.fr"), UNSUPPORTED);
        assert_eq!(friendly_error("ERROR: [youtube] abc: Private video. Sign in if you've been granted access"), PRIVATE);
        assert_eq!(
            friendly_error("ERROR: [instagram] x: Requested content is not available, rate-limit reached or login required"),
            LOGIN
        );
        assert_eq!(friendly_error("ERROR: [youtube] abc: Video unavailable"), UNAVAILABLE);
        assert_eq!(friendly_error("ERROR: Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>"), OFFLINE);
    }

    #[test]
    fn unknown_error_keeps_last_error_line() {
        let tail = "WARNING: truc\nERROR: [site] quelque chose d'inattendu\n";
        assert_eq!(friendly_error(tail), "Erreur : [site] quelque chose d'inattendu");
        assert_eq!(friendly_error(""), "Le téléchargement a échoué.");
    }

    #[test]
    fn path_lookup_finds_executables() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("node.exe"), b"").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(find_in(&path, "node.exe"), Some(dir.path().join("node.exe")));
        assert_eq!(find_in(&path, "deno.exe"), None);
    }
}
