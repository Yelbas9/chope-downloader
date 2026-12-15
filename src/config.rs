//! Réglages de Chope (`%APPDATA%\Chope\config.json`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Config {
    /// Dossier de téléchargement (demandé au premier téléchargement).
    pub download_dir: Option<PathBuf>,
    /// Afficher la liste des résolutions au clic sur Vidéo.
    pub ask_resolution: bool,
    /// Vidéo H.264 lisible partout plutôt que la qualité d'origine.
    pub compat_h264: bool,
}

/// `%APPDATA%\Chope` sous Windows, `~/Library/Application Support/Chope` sur Mac (créé si absent).
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support")).unwrap_or_else(std::env::temp_dir);
    let d = base.join("Chope");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Config {
    pub fn load_from(path: &Path) -> Config {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("sérialisation"))?;
        std::fs::rename(tmp, path)
    }

    pub fn load() -> Config {
        Config::load_from(&data_dir().join("config.json"))
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&data_dir().join("config.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_best_quality_without_questions() {
        let c = Config::default();
        assert!(c.download_dir.is_none() && !c.ask_resolution && !c.compat_h264);
    }

    #[test]
    fn missing_or_corrupt_file_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Config::load_from(&dir.path().join("absent.json")), Config::default());
        let p = dir.path().join("config.json");
        std::fs::write(&p, "{oups").unwrap();
        assert_eq!(Config::load_from(&p), Config::default());
    }

    #[test]
    fn roundtrip_with_accented_folder() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let c = Config { download_dir: Some(PathBuf::from(r"D:\Vidéos téléchargées")), ask_resolution: true, compat_h264: true };
        c.save_to(&p).unwrap();
        assert_eq!(Config::load_from(&p), c);
    }
}
