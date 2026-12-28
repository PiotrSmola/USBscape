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
mod desktop;
mod spot;
#[cfg(unix)]
pub use desktop::*;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
