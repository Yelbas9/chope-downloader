//! Historique des téléchargements réussis (`%APPDATA%\Chope\historique.json`).
//! Il est conservé même si le fichier téléchargé est supprimé.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub url: String,
    /// "video" ou "audio".
    pub kind: String,
    pub file: PathBuf,
    /// Date lisible au moment du téléchargement (heure locale).
    pub date: String,
}

fn read(path: &Path) -> Option<Vec<Entry>> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Historique, du plus récent au plus ancien (vide si absent ou abîmé).
pub fn load_from(path: &Path) -> Vec<Entry> {
    read(path).unwrap_or_default()
}

/// Ajoute une entrée en tête. Un fichier abîmé est mis de côté, pas écrasé.
pub fn append_to(path: &Path, e: Entry) -> std::io::Result<()> {
    let mut list = match read(path) {
        Some(l) => l,
        None => {
            if path.exists() {
                let _ = std::fs::rename(path, path.with_file_name("historique.abime.json"));
            }
            Vec::new()
        }
    };
    list.insert(0, e);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&list).expect("sérialisation"))?;
    std::fs::rename(tmp, path)
}

pub fn default_path() -> PathBuf {
    crate::config::data_dir().join("historique.json")
}

pub fn load() -> Vec<Entry> {
    load_from(&default_path())
}

/// Date et heure locales, « jj/mm/aaaa hh:mm ».
#[cfg(windows)]
pub fn local_date() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}/{:02}/{:04} {:02}:{:02}", t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute)
}

/// Date et heure locales, « jj/mm/aaaa hh:mm ».
#[cfg(unix)]
pub fn local_date() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut t) };
    format!("{:02}/{:02}/{:04} {:02}:{:02}", t.tm_mday, t.tm_mon + 1, t.tm_year + 1900, t.tm_hour, t.tm_min)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str) -> Entry {
        Entry {
            title: title.into(),
            url: "https://x/y".into(),
            kind: "video".into(),
            file: PathBuf::from(r"D:\Vidéos\été.mp4"),
            date: "09/11/2026 22:41".into(),
        }
    }

    #[test]
    fn append_then_load_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("historique.json");
        append_to(&p, entry("premier")).unwrap();
        append_to(&p, entry("deuxième — été")).unwrap();
        let h = load_from(&p);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].title, "deuxième — été");
        assert_eq!(h[1].title, "premier");
    }

    #[test]
    fn missing_or_corrupt_history_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_from(&dir.path().join("absent.json")).is_empty());
        let p = dir.path().join("historique.json");
        std::fs::write(&p, "][").unwrap();
        assert!(load_from(&p).is_empty());
    }

    #[test]
    fn corrupt_history_is_kept_aside_not_overwritten() {
        // Un fichier abîmé ne doit pas être écrasé par l'ajout suivant (on perdrait tout).
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("historique.json");
        std::fs::write(&p, "][").unwrap();
        append_to(&p, entry("nouveau")).unwrap();
        assert_eq!(load_from(&p).len(), 1);
        assert!(dir.path().join("historique.abime.json").exists());
    }

    #[test]
    fn local_date_has_day_month_year_and_time() {
        let d = local_date();
        // « jj/mm/aaaa hh:mm »
        assert_eq!(d.len(), 16, "{d}");
        assert_eq!(&d[2..3], "/");
        assert_eq!(&d[13..14], ":");
    }
}
