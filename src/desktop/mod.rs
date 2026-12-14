use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crate::file_manager::FileManagerState;
use crate::settings_app;
use chrono::Datelike;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, FontData, FontFamily, FontId, Mesh, Painter,
    Pos2, Rect, Rounding, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
    ViewportBuilder,
};

pub(crate) struct SystemDriveInfo {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) total_bytes: u64,
    pub(crate) available_bytes: u64,
    pub(crate) is_system: bool,
}

mod bt_devices;
mod connectivity;
mod context_files;
mod radios;
mod wlan;
mod custom_cursors;
mod desktop_names;
mod percival;
mod radial_geometry;
mod radial_menu;
mod shell_verbs;
pub(crate) mod system_icons;
include!("types.rs");
include!("desktop_organize.rs");
include!("app.rs");
#[cfg(debug_assertions)]
include!("review.rs");
#[cfg(debug_assertions)]
include!("drawer_cycle_review.rs");
#[cfg(debug_assertions)]
include!("media_diagnostics.rs");
include!("shortcuts.rs");
include!("desktop_view.rs");
include!("desktop_layout.rs");
include!("app_drawers.rs");
include!("drawer_links.rs");
include!("drop_choices.rs");
#[cfg(test)]
include!("app_drawer_integration_tests.rs");
include!("layout_storage.rs");
#[cfg(test)]
include!("desktop_layout_tests.rs");
include!("shelf_layout.rs");
include!("taskbar.rs");
include!("wifi.rs");
include!("bluetooth.rs");
include!("music.rs");
include!("notifications.rs");
#[cfg(test)]
include!("notification_layer_tests.rs");
include!("system_status.rs");
include!("personalize.rs");
include!("wallpaper_runtime.rs");
include!("wallpaper_input.rs");
#[cfg(debug_assertions)]
include!("wallpaper_input_review.rs");
include!("start_menu.rs");
include!("helpers.rs");
include!("app_icons.rs");
include!("fonts.rs");
include!("backdrop.rs");
include!("windows.rs");
include!("window_preview.rs");
include!("platform.rs");

pub(crate) fn open_system_path(path: &PathBuf) {
    platform::open_path(path);
}

pub(crate) fn known_folder_path(name: &str) -> Option<PathBuf> {
    platform::known_folder_path(name)
}

pub(crate) fn delete_system_paths(paths: &[PathBuf]) {
    platform::delete_paths(paths);
}

pub(crate) fn system_drives() -> Vec<SystemDriveInfo> {
    platform::system_drives()
}

pub(crate) fn system_start_key_held() -> bool {
    platform::start_key_held()
}

pub(crate) fn application_icon(path: &PathBuf) -> Option<ColorImage> {
    #[cfg(windows)]
    {
        platform::application_icon(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}
pub(crate) fn take_system_start_key_press() -> bool {
    platform::take_start_key_press()
}
