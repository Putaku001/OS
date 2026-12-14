#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_art;
mod desktop;
mod file_manager;
mod mbs;
mod settings_app;
mod shortcuts;
mod wallpaper_player;
mod wallpapers;

fn main() -> eframe::Result {
    #[cfg(debug_assertions)]
    if wallpaper_player::run_diagnostics_if_requested() {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if desktop::run_media_diagnostics_if_requested() {
        return Ok(());
    }
    desktop::run()
}
