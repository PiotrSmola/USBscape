//! A second copy of this program with the rights of an administrator. It gives
//! its answer through a pipe, because it has no console and must not write to a
//! file that somebody else picked.
use super::ffi::wide;
use std::{
    fs::OpenOptions,
    io::{self, Write},
    mem::zeroed,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use usb_core::Cause;
use windows_sys::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, ReadFile},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            Pipes::*,
            Threading::WaitForSingleObject,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
const FOLDER: &str = r"\\.\pipe\";
/// More than the longest answer.
const ROOM: u32 = 64 << 10;

fn system(e: io::Error) -> Cause {
    Cause::System(e.to_string())
}
struct Pipe(OwnedHandle);
impl Pipe {
    fn new(name: &str) -> io::Result<Self> {
        // SAFETY: NUL-terminated name, ownership of the handle moves once.
        unsafe {
            let h = CreateNamedPipeW(
                wide(&format!("{FOLDER}{name}")).as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                ROOM,
                0,
                null(),
            );
            if h == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(OwnedHandle::from_raw_handle(h)))
        }
    }
    /// What the other side left before it closed. Nothing if it never came.
    fn rest(&self) -> Vec<u8> {
        let mut all = Vec::new();
        let mut b = [0; 4096];
        while all.len() < ROOM as usize {
            let mut n = 0;
            let ok = unsafe {
                let h = self.0.as_raw_handle();
                ReadFile(h, b.as_mut_ptr(), b.len() as _, &mut n, null_mut())
            };
            if ok == 0 || n == 0 {
                break;
            }
            all.extend_from_slice(&b[..n as usize]);
        }
        all
    }
}
fn leave(name: &str, answer: &[u8]) -> io::Result<()> {
    // Never a path to something else than such a pipe.
    let plain = |s: &str| s.bytes().all(|c| c.is_ascii_alphanumeric());
    if !name.strip_prefix("usbscape-").is_some_and(plain) || answer.len() > ROOM as usize {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut to = OpenOptions::new()
        .write(true)
        // The other side must not borrow the rights of this one.
        .security_qos_flags(windows_sys::Win32::Storage::FileSystem::SECURITY_ANONYMOUS)
        .open(format!("{FOLDER}{name}"))?;
    to.write_all(answer)
}
/// Called by the second copy.
pub fn answer(what: &[u8]) -> io::Result<()> {
    let name = crate::value("--to").ok_or(io::ErrorKind::InvalidInput)?;
    leave(&name.to_string_lossy(), what)
}
/// Windows asks for consent, then the second copy reads one disk.
pub fn elevated(what: &str) -> Result<Vec<u8>, Cause> {
    through(&std::env::current_exe().map_err(system)?, what)
}
fn through(exe: &std::path::Path, what: &str) -> Result<Vec<u8>, Cause> {
    let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
    let unique = since.unwrap_or_default().as_nanos() as u64 ^ u64::from(std::process::id()) << 40;
    let name = format!("usbscape-{unique:016x}");
    let pipe = Pipe::new(&name).map_err(system)?;
    let exe = wide(&exe.to_string_lossy());
    let args = wide(&format!("--health {what} --to {name}"));
    // SAFETY: All strings outlive the call. The process handle is closed once.
    unsafe {
        // Without a window of ours the question may open behind others.
        let mut front = GetForegroundWindow();
        let mut owner = 0;
        GetWindowThreadProcessId(front, &mut owner);
        if owner != std::process::id() {
            front = null_mut()
        }
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _) >= 0;
        let mut run = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as _,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: front,
            lpVerb: w!("runas"),
            lpFile: exe.as_ptr(),
            lpParameters: args.as_ptr(),
            nShow: SW_HIDE,
            ..zeroed()
        };
        let ok = ShellExecuteExW(&mut run);
        let error = GetLastError();
        if com {
            CoUninitialize()
        }
        if ok == 0 {
            return Err(match error {
                ERROR_CANCELLED | ERROR_ACCESS_DENIED => Cause::Refused,
                e => system(io::Error::from_raw_os_error(e as _)),
            });
        }
        if !run.hProcess.is_null() {
            let process = OwnedHandle::from_raw_handle(run.hProcess);
            // A sleeping disk needs its time for every question.
            WaitForSingleObject(process.as_raw_handle(), 90_000);
        }
    }
    let answer = pipe.rest();
    if answer.is_empty() {
        return Err(Cause::System(String::new()));
    }
    Ok(answer)
}
#[cfg(test)]
mod tests {
    use super::*;
    /// With the program itself, whose path is in USBSCAPE_EXE.
    #[test]
    #[ignore = "asks for consent"]
    fn a_second_copy_answers() {
        let exe = std::env::var_os("USBSCAPE_EXE").expect("set USBSCAPE_EXE");
        let reply = through(exe.as_ref(), "9999:0000:0000").unwrap();
        let answer: crate::health::Answer = serde_json::from_slice(&reply).unwrap();
        assert_eq!(answer, Err(Cause::Gone));
    }
    #[test]
    fn an_answer_stays_in_the_pipe_until_it_is_read() {
        let name = format!("usbscape-test{}", std::process::id());
        let pipe = Pipe::new(&name).unwrap();
        assert!(Pipe::new(&name).is_err());
        let long = vec![7; 20_000];
        leave(&name, &long).unwrap();
        assert!(pipe.rest() == long);
        // Nobody came.
        let name = format!("usbscape-none{}", std::process::id());
        assert!(Pipe::new(&name).unwrap().rest().is_empty());
        for bad in ["usbscape-../x", r"usbscape-a\b", "other", "usbscape-a:b"] {
            assert!(leave(bad, b"x").is_err());
        }
    }
}
