//! Every report of mice and keyboards with the time of its arrival, straight
//! from Windows. It listens only while a test is on show, and only while the
//! window of the program is in front.
use crate::{
    Mail,
    input::{Tap, What},
};
use std::{
    collections::HashMap,
    mem::zeroed,
    ptr::{null, null_mut},
    sync::mpsc::{self, Sender},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, SetThreadPriority,
                THREAD_PRIORITY_TIME_CRITICAL,
            },
        },
        UI::{Input::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub struct Listener {
    thread: u32,
    join: Option<JoinHandle<()>>,
}
impl Listener {
    pub fn start(tx: Sender<Tap>, mail: Mail) -> Option<Self> {
        let (ready, started) = mpsc::channel();
        let join = std::thread::spawn(move || unsafe { listen(tx, mail, ready) });
        let thread = started.recv().ok().flatten()?;
        Some(Self {
            thread,
            join: Some(join),
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
fn devices(flags: u32, hwnd: HWND) -> [RAWINPUTDEVICE; 2] {
    // Generic desktop page: mouse and keyboard.
    [2, 6].map(|usage| RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: usage,
        dwFlags: flags,
        hwndTarget: hwnd,
    })
}
fn register(flags: u32, hwnd: HWND) -> bool {
    let list = devices(flags, hwnd);
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    unsafe { RegisterRawInputDevices(list.as_ptr(), 2, size) != 0 }
}
/// Vendor and product from `\\?\HID#VID_046D&PID_C08B&MI_00#…`. Bluetooth writes
/// `VID&0002046d_PID&b023`, with the source of the number in front.
fn vendor(name: &str) -> Option<(u16, u16)> {
    let name = name.to_ascii_uppercase();
    let hex = |key: &str| {
        let rest = &name[name.find(key)? + key.len()..];
        let rest = rest.strip_prefix(['_', '&'])?;
        let end = rest.find(|c: char| !c.is_ascii_hexdigit());
        let digits = &rest[..end.unwrap_or(rest.len())];
        u16::from_str_radix(digits.get(digits.len().checked_sub(4)?..)?, 16).ok()
    };
    Some((hex("VID")?, hex("PID")?))
}
unsafe fn source(device: HANDLE) -> Option<(u16, u16)> {
    unsafe {
        let mut n = 0;
        GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, null_mut(), &mut n);
        let mut name = vec![0_u16; n.clamp(1, 1024) as usize];
        let mut n = name.len() as u32;
        let got = GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, name.as_mut_ptr().cast(), &mut n);
        if got == u32::MAX {
            return None;
        }
        vendor(&String::from_utf16_lossy(&name))
    }
}
fn in_front() -> bool {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut id);
        id == GetCurrentProcessId()
    }
}
/// What one report says. A single one can hold movement and several buttons.
fn events(raw: &RAWINPUT, mut say: impl FnMut(What)) {
    unsafe {
        if raw.header.dwType == RIM_TYPEMOUSE {
            let m = raw.data.mouse;
            if m.lLastX != 0 || m.lLastY != 0 {
                // Tablets and virtual machines send places instead of steps.
                let step = m.usFlags as u32 & MOUSE_MOVE_ABSOLUTE as u32 == 0;
                let by = [m.lLastX as f32, m.lLastY as f32];
                say(What::Move(if step { by } else { [0.; 2] }))
            }
            let (flags, data) = (
                u32::from(m.Anonymous.Anonymous.usButtonFlags),
                m.Anonymous.Anonymous.usButtonData,
            );
            // Pairs of bits for down and up: left, right, middle, back, forward.
            for i in 0..5 {
                for (bit, down) in [(1 << (i * 2), true), (2 << (i * 2), false)] {
                    if flags & bit != 0 {
                        say(What::Button(i, down))
                    }
                }
            }
            if flags & RI_MOUSE_WHEEL != 0 && data != 0 {
                say(What::Wheel((data as i16) > 0))
            }
        } else if raw.header.dwType == RIM_TYPEKEYBOARD {
            let k = raw.data.keyboard;
            let flags = u32::from(k.Flags);
            let code = match (flags & RI_KEY_E1 != 0, flags & RI_KEY_E0 != 0, k.MakeCode) {
                // Pause sends two codes, the second one with an empty key.
                (true, _, 0x1d) => 0xe11d,
                (_, _, 0) => return,
                (_, true, c) => 0xe000 | c,
                (_, _, c) => c,
            };
            // Made up by the driver around extended keys.
            if k.VKey != 0xff {
                say(What::Key(code, flags & RI_KEY_BREAK == 0))
            }
        }
    }
}
/// When reports that were handed over together were sent. A busy computer keeps
/// some back, and one moment for all of them would look like a faster mouse.
fn spread(before: Instant, now: Instant, n: u32) -> impl Iterator<Item = Instant> {
    let span = now.saturating_duration_since(before);
    let step = span.min(Duration::from_millis(100)) / n.max(1);
    (0..n).rev().map(move |back| now - step * back)
}
unsafe fn listen(tx: Sender<Tap>, mail: Mail, ready: Sender<Option<u32>>) {
    unsafe {
        let class = w!("USBscape.Raw.1");
        let c = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class,
            ..zeroed()
        };
        RegisterClassW(&c);
        let hwnd = CreateWindowExW(
            0,
            class,
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            c.hInstance,
            null(),
        );
        // A window that nobody sees gets reports only as a sink.
        if hwnd.is_null() || !register(RIDEV_INPUTSINK, hwnd) {
            let _ = ready.send(None);
            return;
        }
        // Reports must not wait behind the picture that is being drawn.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let _ = ready.send(Some(GetCurrentThreadId()));
        let mut names = HashMap::new();
        let (mut away, mut poked) = (false, Instant::now());
        let (mut front, mut asked) = (in_front(), Instant::now());
        let mut take = |raw: &RAWINPUT, at: Instant| {
            // Asking for every movement would cost more than the movement.
            // Keys are never read while another program is in front.
            let moved = raw.header.dwType == RIM_TYPEMOUSE;
            if !moved || at.duration_since(asked) > Duration::from_millis(20) {
                (front, asked) = (in_front(), at)
            }
            if !front {
                if !std::mem::replace(&mut away, true) {
                    let what = What::Away;
                    let _ = tx.send(Tap {
                        at,
                        from: None,
                        what,
                    });
                    mail.poke()
                }
                return;
            }
            away = false;
            let device = raw.header.hDevice;
            let from = *names
                .entry(device as isize)
                .or_insert_with(|| source(device));
            let mut now = false;
            events(raw, |what| {
                now |= !matches!(what, What::Move(_));
                let _ = tx.send(Tap { at, from, what });
            });
            // A new picture for thousands of reports a second would be waste.
            if now || at.duration_since(poked) > Duration::from_millis(30) {
                poked = at;
                mail.poke()
            }
        };
        // Mice with 8000 reports a second: always take all that wait, never one
        // by one. Mixing both ways can give the same report twice.
        let head = size_of::<RAWINPUTHEADER>() as u32;
        let mut heap = vec![zeroed::<RAWINPUT>(); 64];
        let mut msg = zeroed::<MSG>();
        let news = QS_RAWINPUT | QS_POSTMESSAGE;
        let (mut all, mut before) = (Vec::new(), Instant::now());
        while PeekMessageW(&mut msg, null_mut(), WM_QUIT, WM_QUIT, PM_REMOVE) == 0 {
            // Looking for the end above can hide a report that comes at that very
            // moment, so the wait is never long.
            MsgWaitForMultipleObjects(0, null(), 0, 100, news);
            let at = Instant::now();
            // From here on the next report ends the wait again.
            GetQueueStatus(news);
            loop {
                // The last report may be read past its end, see below.
                let mut size = (size_of::<RAWINPUT>() * (heap.len() - 1)) as u32;
                let n = GetRawInputBuffer(heap.as_mut_ptr(), &mut size, head);
                if n == 0 || n == u32::MAX {
                    break;
                }
                // Reports of keyboards are shorter than those of mice.
                let mut next = heap.as_ptr().cast::<u8>();
                for i in 0..n {
                    if i > 0 {
                        let past = (*next.cast::<RAWINPUTHEADER>()).dwSize as usize;
                        next = next.add(past.next_multiple_of(8));
                    }
                    all.push(next.cast::<RAWINPUT>().read_unaligned())
                }
            }
            let times = spread(before, at, all.len() as u32);
            for (raw, at) in all.drain(..).zip(times) {
                take(&raw, at)
            }
            before = at
        }
        register(RIDEV_REMOVE, null_mut());
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_from_one_batch_are_spread_over_the_wait() {
        let ms = Duration::from_millis;
        let start = Instant::now();
        let at = |n, wait| -> Vec<_> {
            let all = spread(start, start + ms(wait), n);
            all.map(|t| t.duration_since(start).as_millis()).collect()
        };
        assert_eq!(at(0, 50), []);
        assert_eq!(at(1, 5000), [5000]);
        assert_eq!(at(5, 50), [10, 20, 30, 40, 50]);
        // Longer than any hiccup: the hand was resting.
        assert_eq!(at(2, 5000), [4950, 5000]);
    }
    #[test]
    fn names_of_devices_give_vendor_and_product() {
        let usb = r"\\?\HID#VID_1532&PID_00C1&MI_00#8&2f&0&0000#{378de44c}";
        assert_eq!(vendor(usb), Some((0x1532, 0x00c1)));
        let radio = r"\\?\HID#{00001812-0000}_Dev_VID&02046d_PID&b023_REV&0011#9";
        assert_eq!(vendor(radio), Some((0x046d, 0xb023)));
        assert_eq!(vendor(r"\\?\ACPI#PNP0303#4"), None);
        assert_eq!(vendor("VID_1&PID_żó"), None);
    }
    #[test]
    fn a_report_can_say_several_things() {
        let mut raw = unsafe { zeroed::<RAWINPUT>() };
        raw.header.dwType = RIM_TYPEMOUSE;
        raw.data.mouse.lLastX = 3;
        raw.data.mouse.Anonymous.Anonymous.usButtonFlags = 1 | 8 | 0x400;
        raw.data.mouse.Anonymous.Anonymous.usButtonData = -120_i16 as u16;
        let mut all = vec![];
        events(&raw, |w| all.push(w));
        let button = What::Button;
        let want = [
            What::Move([3., 0.]),
            button(0, true),
            button(1, false),
            What::Wheel(false),
        ];
        assert_eq!(all, want);
        raw = unsafe { zeroed() };
        raw.header.dwType = RIM_TYPEKEYBOARD;
        raw.data.keyboard.MakeCode = 0x1d;
        raw.data.keyboard.Flags = 3;
        let mut all = vec![];
        events(&raw, |w| all.push(w));
        assert_eq!(all, [What::Key(0xe01d, false)]);
    }
}
