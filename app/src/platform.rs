//! What differs between systems: tray, window placement, GPU choice, folders.
#[cfg(windows)]
mod ffi;
#[cfg(windows)]
pub use ffi::*;
#[cfg(windows)]
mod raw;
#[cfg(windows)]
mod rights;
#[cfg(windows)]
pub use raw::Listener;
#[cfg(windows)]
pub use rights::{answer, elevated};

#[cfg(unix)]
mod desktop {
    use crate::{Mail, Place, Surface};
    use egui::{Rect, pos2, vec2};
    use std::{
        path::PathBuf,
        process::Command,
        sync::mpsc::{Receiver, RecvTimeoutError},
        time::Duration,
    };
    use usb_core::Cause;

    pub type Gpu = ();
    pub fn prepare() {}
    pub fn stop() {}
    pub fn close() {}
    pub fn covered() -> bool {
        false
    }
    pub fn uncover() {}
    pub fn park() {}
    pub fn unpark() -> bool {
        true
    }
    pub use crate::pump::screen::hertz;
    pub fn lost() -> bool {
        false
    }
    pub fn live(_: bool, _: crate::Pace, _: &Mail) {}
    pub fn latest() -> Option<crate::glass::Shot> {
        None
    }
    pub fn wake() {}
    pub fn wait<T>(inbox: &Receiver<T>, limit: Option<Duration>) -> Result<T, RecvTimeoutError> {
        match limit {
            Some(t) => inbox.recv_timeout(t),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        }
    }
    pub fn room() -> egui::Vec2 {
        egui::Vec2::INFINITY
    }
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
    pub fn start(_: &Mail, _: &storage::Settings) -> bool {
        false
    }
    pub fn status(_: u8) {}
    pub fn configure(_: &storage::Settings) {}
    pub fn autostart(_: bool) -> bool {
        false
    }
    pub fn accepts_toast() -> bool {
        false
    }
    pub fn trim() {}
    pub fn pin(_: bool) {}
    pub fn style(_: &eframe::CreationContext<'_>, _: Surface, _: bool) {}
    pub fn gpu(_: &mut Option<Gpu>) -> egui_wgpu::WgpuConfiguration {
        Default::default()
    }
    /// Only for `--panel` and `--toast`, there is no tray here.
    pub fn place(surface: Surface) -> Place {
        let panel = surface == Surface::Panel;
        let pane = egui::Vec2::from(if panel { crate::PANEL } else { crate::TOAST });
        let pane = Rect::from_min_size(pos2(24., 24.), pane);
        let icon = Rect::from_center_size(
            pos2(pane.right() - 190., pane.bottom() + 40.),
            vec2(32., 40.),
        );
        Place {
            size: pane.size() + vec2(48., if panel { 88. } else { 48. }),
            pane,
            icon: panel.then_some(icon),
            corner: None,
            behind: None,
        }
    }
    fn open(what: &std::ffi::OsStr) {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        // Wait on a thread, so that no zombie process is left behind.
        if let Ok(mut c) = Command::new(program).arg(what).spawn() {
            std::thread::spawn(move || c.wait());
        }
    }
    pub fn manager() {
        open(std::ffi::OsStr::new(if cfg!(target_os = "macos") {
            "/System/Applications/Utilities/System Information.app"
        } else {
            "/sys/bus/usb/devices"
        }))
    }
    /// What the kernel says about one device, as files. macOS has no page for a
    /// single one, but its overview lists all of them.
    pub fn properties(node: &str) {
        let path = std::path::Path::new("/sys/bus/usb/devices").join(node);
        if cfg!(target_os = "linux") && !node.contains('/') && path.is_dir() {
            open(path.as_os_str())
        } else {
            manager()
        }
    }
    /// Called by the second copy, see `elevated`.
    pub fn answer(what: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        std::io::stdout().write_all(what)
    }
    /// The system asks for a password, then a second copy of this program reads
    /// one disk as an administrator.
    pub fn elevated(what: &str) -> Result<Vec<u8>, Cause> {
        let system = |e: std::io::Error| Cause::System(e.to_string());
        let exe = std::env::current_exe().map_err(system)?;
        let run = Command::new("pkexec")
            .arg(exe)
            .args(["--health", what])
            .output();
        let out = match run {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Cause::System("pkexec".into()));
            }
            other => other.map_err(system)?,
        };
        match out.status.code() {
            Some(0) => Ok(out.stdout),
            // Closed by the person, or a wrong password.
            Some(126 | 127) => Err(Cause::Refused),
            _ => Err(Cause::System(
                String::from_utf8_lossy(&out.stderr).trim().into(),
            )),
        }
    }
    pub fn double_click() -> Duration {
        Duration::from_millis(500)
    }
    /// Other systems keep single devices from programs without special rights.
    /// The window then counts what it receives itself.
    pub struct Listener;
    impl Listener {
        pub fn start(_: std::sync::mpsc::Sender<crate::input::Tap>, _: Mail) -> Option<Self> {
            None
        }
    }
    pub fn reveal(path: &std::path::Path) {
        open(path.parent().unwrap_or(path).as_os_str())
    }
    pub fn pictures() -> Option<PathBuf> {
        let named = Command::new("xdg-user-dir").arg("PICTURES").output().ok();
        let named = named.and_then(|o| String::from_utf8(o.stdout).ok());
        let named = named
            .map(|s| PathBuf::from(s.trim()))
            .filter(|p| p.is_absolute());
        named.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join("Pictures")))
    }
}
#[cfg(unix)]
pub use desktop::*;
