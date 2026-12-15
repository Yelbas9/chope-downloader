#![cfg_attr(windows, windows_subsystem = "windows")]

mod config;
mod formats;
mod history;
mod job;
mod progress;
mod shell;
mod tools;
mod ui;

fn main() {
    // Pour que Chope apparaisse dans la recherche du menu Démarrer.
    #[cfg(windows)]
    shell::ensure_start_menu_shortcut();
    ui::run();
}
