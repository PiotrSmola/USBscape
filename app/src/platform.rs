use crate::Action;
#[cfg(windows)]
use egui::Context;
use std::sync::mpsc::Sender;
#[cfg(windows)]
mod ffi;
#[cfg(windows)]
pub use ffi::*;

#[cfg(unix)]
mod desktop {
    use super::*;
    pub fn first() -> bool {
        true
    }
    pub fn polish() -> bool {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
            .is_some_and(|s| s.starts_with("pl"))
    }
    pub fn effects() -> (bool, bool, bool) {
        (true, true, true)
    }
    pub fn start(
        _: &eframe::CreationContext<'_>,
        _: Sender<Action>,
        _: &storage::Settings,
    ) -> bool {
        false
    }
    pub fn style(_: bool) {}
    pub fn anchor(_: f32) -> egui::Pos2 {
        egui::pos2(40., 40.)
    }
    pub fn status(_: u8, _: Option<&str>) {}
    pub fn configure(_: &storage::Settings) {}
    pub fn autostart(_: bool) -> bool {
        false
    }
    pub fn manager() {
        let _ = std::process::Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
        .arg(if cfg!(target_os = "macos") {
            "/System/Applications/Utilities/System Information.app"
        } else {
            "/sys/bus/usb/devices"
        })
        .spawn();
    }
}
#[cfg(unix)]
pub use desktop::*;
