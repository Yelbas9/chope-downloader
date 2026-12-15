//! Petites fonctions macOS : presse-papiers, ouverture de fichiers.

use std::path::Path;
use std::process::Command;

/// Texte du presse-papiers, s'il y en a.
pub fn clipboard_text() -> Option<String> {
    let out = Command::new("/usr/bin/pbpaste").env("LANG", "en_US.UTF-8").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    (!s.is_empty()).then_some(s)
}

/// Ouvre un fichier ou un dossier avec l'application par défaut.
pub fn open(target: &Path) {
    let _ = Command::new("/usr/bin/open").arg(target).spawn();
}

/// Ouvre le Finder sur le dossier du fichier, avec le fichier sélectionné.
pub fn show_in_folder(file: &Path) {
    if file.exists() {
        let _ = Command::new("/usr/bin/open").arg("-R").arg(file).spawn();
    } else if let Some(dir) = file.parent().filter(|d| d.is_dir()) {
        open(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "remplace le presse-papiers"]
    fn clipboard_keeps_accents() {
        let mut c = Command::new("/usr/bin/pbcopy").env("LANG", "en_US.UTF-8").stdin(std::process::Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        c.stdin.take().unwrap().write_all("https://exemple.fr/été".as_bytes()).unwrap();
        c.wait().unwrap();
        assert_eq!(clipboard_text().as_deref(), Some("https://exemple.fr/été"));
    }
}
