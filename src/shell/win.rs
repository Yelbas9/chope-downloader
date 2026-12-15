//! Petites fonctions Windows : presse-papiers, ouverture de fichiers, raccourci du menu Démarrer.

use std::path::Path;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

const CF_UNICODETEXT: u32 = 13;

/// Texte du presse-papiers, s'il y en a.
pub fn clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let result = (|| {
            let h: HANDLE = GetClipboardData(CF_UNICODETEXT).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut len = 0;
            while *p.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Ouvre un fichier ou un dossier avec l'application par défaut.
pub fn open(target: &Path) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(target.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

/// Crée (ou remplace) un raccourci `.lnk` vers `target`.
pub fn create_shortcut(lnk: &Path, target: &Path, description: &str) -> windows::core::Result<()> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::Interface;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetDescription(&HSTRING::from(description))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

/// Cible d'un raccourci `.lnk`.
pub fn shortcut_target(lnk: &Path) -> Option<std::path::PathBuf> {
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::Interface;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        let mut fd = WIN32_FIND_DATAW::default();
        link.GetPath(&mut buf, &mut fd, 0).ok()?;
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

/// Raccourci « Chope » dans le menu Démarrer, pointant vers l'exe courant
/// (recréé s'il manque ou si le dossier a été déplacé).
pub fn ensure_start_menu_shortcut() {
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let lnk = std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Chope.lnk");
    let Ok(exe) = std::env::current_exe() else { return };
    if shortcut_target(&lnk).as_deref() != Some(exe.as_path()) {
        let _ = create_shortcut(&lnk, &exe, "Télécharger vidéos et musiques depuis un lien");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "ouvre une fenêtre de l'Explorateur (vérifiée par un script)"]
    fn show_in_folder_with_spaces_and_accents() {
        let f = std::path::PathBuf::from(std::env::var("CHOPE_TEST_FILE").expect("CHOPE_TEST_FILE"));
        show_in_folder(&f);
        std::thread::sleep(std::time::Duration::from_secs(2));
    }

    #[test]
    fn shortcut_points_to_target() {
        let dir = tempfile::tempdir().unwrap();
        let lnk = dir.path().join("Chope.lnk");
        let target = std::env::current_exe().unwrap();
        create_shortcut(&lnk, &target, "Télécharger vidéos et musiques").unwrap();
        assert_eq!(shortcut_target(&lnk).unwrap(), target);
    }
}

/// Ouvre l'Explorateur sur le dossier du fichier, avec le fichier sélectionné.
/// (`explorer /select,` se trompe dès que le chemin contient des espaces.)
pub fn show_in_folder(file: &Path) {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    if !file.exists() {
        if let Some(dir) = file.parent().filter(|d| d.is_dir()) {
            open(dir);
        }
        return;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let pidl = ILCreateFromPathW(&HSTRING::from(file.as_os_str()));
        if pidl.is_null() {
            return;
        }
        let _ = SHOpenFolderAndSelectItems(pidl, None, 0);
        ILFree(Some(pidl));
    }
}
