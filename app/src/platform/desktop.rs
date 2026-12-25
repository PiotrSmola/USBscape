//! What Linux and macOS have in common.
use crate::{Action, Mail, Msg, arg};
use std::{
    io::{Read, Write},
    os::unix::{
        fs::MetadataExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
    time::Duration,
};
use usb_core::Cause;

/// The window library opens the graphics card for every window. This only
/// stands for the memory that is worth giving back a while later.
pub struct Gpu;
pub fn prepare() {}
pub fn covered() -> bool {
    false
}
pub fn uncover() {}
pub fn park() {}
pub fn unpark() -> bool {
    true
}
pub use crate::pump::{
    idle::{wait, wake},
    screen::hertz,
};
pub fn lost() -> bool {
    false
}
pub fn live(_: bool, _: crate::Pace, _: &Mail) {}
pub fn latest() -> Option<crate::glass::Shot> {
    None
}
pub fn room() -> egui::Vec2 {
    egui::Vec2::INFINITY
}
/// Whether the panel can wait out of sight, so that a click only shows it.
pub fn parks() -> bool {
    false
}
pub fn pin(_: bool) {}
/// Where a second start finds the running copy.
fn meeting() -> Option<PathBuf> {
    let own = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let own = own.filter(|d| d.is_dir()).map(|d| d.join("usbscape.sock"));
    own.or_else(|| Some(storage::location().ok()?.join("instance.sock")))
}
static DOOR: Mutex<Option<UnixListener>> = Mutex::new(None);
/// The file of this program and what it looked like when it was started.
static FILE: OnceLock<Option<(PathBuf, (u64, i64))>> = OnceLock::new();
fn look(file: &Path) -> Option<(u64, i64)> {
    let m = file.metadata().ok()?;
    Some((m.ino(), m.mtime()))
}
/// The new version, once an update has replaced this one.
pub fn update() -> Option<&'static Path> {
    let (file, then) = FILE.get()?.as_ref()?;
    look(file).is_some_and(|now| now != *then).then_some(file)
}
/// False if a copy is already running. It comes to the front then, or leaves
/// when it is an old version.
pub fn first() -> bool {
    FILE.get_or_init(|| {
        let file = std::env::current_exe().ok()?;
        let now = look(&file)?;
        Some((file, now))
    });
    let Some(path) = meeting() else {
        return true;
    };
    if let Ok(mut other) = UnixStream::connect(&path) {
        let _ = other.write_all(if arg("--background") { b"-" } else { b"+" });
        let _ = other.set_read_timeout(Some(Duration::from_secs(20)));
        let mut word = [0];
        // Its end of the line closes when it is gone.
        let leaves = matches!(other.read(&mut word), Ok(1));
        if !leaves || !matches!(other.read(&mut word), Ok(0)) {
            return false;
        }
    }
    // Left behind by a copy that is gone.
    let _ = std::fs::remove_file(&path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut door) = DOOR.lock() {
        *door = UnixListener::bind(&path).ok()
    }
    true
}
/// Open the window whenever the program is started again.
pub fn answer_the_door(mail: &Mail) {
    let door = DOOR.lock().ok().and_then(|mut d| d.take());
    let (Some(door), mail) = (door, mail.clone()) else {
        return;
    };
    std::thread::spawn(move || {
        for mut guest in door.incoming().flatten() {
            let _ = guest.set_read_timeout(Some(Duration::from_secs(1)));
            let mut word = [0];
            if guest.read_exact(&mut word).is_err() {
                continue;
            }
            if update().is_some() {
                let _ = guest.write_all(b"x");
                mail.send(Msg::Do(Action::Quit));
                // Stays open until the very end, see `first`.
                std::mem::forget(guest)
            } else if word == *b"+" {
                mail.send(Msg::Do(Action::Map));
            }
        }
    });
}
/// For places that take text with tags.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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
    let path = Path::new("/sys/bus/usb/devices").join(node);
    if cfg!(target_os = "linux") && !node.contains('/') && path.is_dir() {
        open(path.as_os_str())
    } else {
        manager()
    }
}
/// Called by the second copy, see `elevated`.
pub fn answer(what: &[u8]) -> std::io::Result<()> {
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
/// Other systems keep single devices from programs without special rights.
/// The window then counts what it receives itself.
pub struct Listener;
impl Listener {
    pub fn start(_: std::sync::mpsc::Sender<crate::input::Tap>, _: Mail) -> Option<Self> {
        None
    }
}
pub fn reveal(path: &Path) {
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
