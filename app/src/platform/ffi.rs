//! Native tray window with its own message loop. It can wake a hidden winit window.
use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    mem::zeroed,
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering::Relaxed},
        mpsc,
    },
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Globalization::GetUserDefaultUILanguage,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Power::*, Registry::*, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
const CLICK: u32 = WM_APP + 10;
const OPEN: u32 = WM_APP + 11;
const KEY: u32 = WM_APP + 12;
static DATA: OnceLock<(Sender<Action>, Context, u32)> = OnceLock::new();
static TRAY: AtomicIsize = AtomicIsize::new(0);
static MAIN: AtomicIsize = AtomicIsize::new(0);
static PL: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicU8 = AtomicU8::new(0);
fn tray() -> HWND {
    TRAY.load(Relaxed) as HWND
}
fn main_hwnd() -> HWND {
    MAIN.load(Relaxed) as HWND
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn fill(out: &mut [u16], s: &str) {
    let n = out.len() - 1;
    for (a, b) in out[..n].iter_mut().zip(s.encode_utf16()) {
        *a = b
    }
}
pub fn first() -> bool {
    unsafe {
        // Intentionally keep the single-instance mutex until process exit.
        let mutex = CreateMutexW(null(), 0, w!("Local\\USBscape.Instance.1"));
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let hwnd = FindWindowW(w!("USBscape.Tray.1"), null());
            if !hwnd.is_null() {
                PostMessageW(hwnd, OPEN, 0, 0);
            }
            return false;
        }
    }
    true
}
pub fn polish() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x15 }
}
pub fn effects() -> (bool, bool, bool) {
    unsafe {
        let mut motion = 1u32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut motion as *mut u32).cast(),
            0,
        );
        let mut glass = 1u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut glass as *mut u32).cast(),
            &mut 4,
        );
        let mut power = zeroed::<SYSTEM_POWER_STATUS>();
        let ac = GetSystemPowerStatus(&mut power) == 0 || power.ACLineStatus != 0;
        (
            motion != 0,
            glass != 0,
            ac && GetSystemMetrics(SM_REMOTESESSION) == 0,
        )
    }
}
pub fn autostart(on: bool) -> bool {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("USBscape");
    unsafe {
        if on {
            let Ok(path) = std::env::current_exe() else {
                return false;
            };
            let data = wide(&format!("\"{}\" --background", path.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as _,
            ) == 0
        } else {
            matches!(
                RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name),
                0 | ERROR_FILE_NOT_FOUND
            )
        }
    }
}
pub fn manager() {
    let _ = std::process::Command::new("mmc.exe")
        .arg("devmgmt.msc")
        .spawn();
}
pub fn anchor(scale: f32) -> egui::Pos2 {
    unsafe {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as _,
            hWnd: tray(),
            uID: 1,
            ..zeroed()
        };
        let mut icon = zeroed::<RECT>();
        if Shell_NotifyIconGetRect(&id, &mut icon) != 0 {
            icon.right = GetSystemMetrics(SM_CXSCREEN);
            icon.bottom = GetSystemMetrics(SM_CYSCREEN)
        }
        let monitor = MonitorFromPoint(
            POINT {
                x: icon.right - 1,
                y: icon.bottom - 1,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..zeroed()
        };
        GetMonitorInfoW(monitor, &mut m);
        let r = m.rcWork;
        let x = (icon.right as f32 / scale - 380.)
            .min(r.right as f32 / scale - 772.)
            .max(r.left as f32 / scale + 12.);
        let y = if icon.bottom < (r.bottom + r.top) / 2 {
            r.top as f32 / scale + 12.
        } else {
            r.bottom as f32 / scale - 612.
        };
        egui::pos2(x, y.max(r.top as f32 / scale))
    }
}
pub fn style(panel: bool) {
    let h = main_hwnd();
    if h.is_null() {
        return;
    }
    unsafe {
        let flags =
            GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & !(WS_EX_TOOLWINDOW | WS_EX_APPWINDOW);
        let flags = flags
            | if panel {
                WS_EX_TOOLWINDOW
            } else {
                WS_EX_APPWINDOW
            };
        SetWindowLongPtrW(h, GWL_EXSTYLE, flags as _);
        let backdrop = if panel { 3u32 } else { 1 };
        DwmSetWindowAttribute(
            h,
            DWMWA_SYSTEMBACKDROP_TYPE as _,
            (&backdrop as *const u32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            (&2u32 as *const u32).cast(),
            4,
        );
    }
}
fn icon(op: u32, msg: Option<&str>) -> bool {
    unsafe {
        let mut item = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: tray(),
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP,
            uCallbackMessage: CLICK,
            ..zeroed()
        };
        fill(&mut item.szTip, "USBscape");
        if let Some(message) = msg {
            item.uFlags |= NIF_INFO;
            fill(&mut item.szInfoTitle, "USBscape");
            fill(&mut item.szInfo, message);
            item.dwInfoFlags = NIIF_INFO;
        }
        let mut data = crate::icon(LEVEL.load(Relaxed)).rgba;
        for px in data.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        item.hIcon = CreateIcon(
            GetModuleHandleW(null()),
            32,
            32,
            1,
            32,
            [0; 128].as_ptr(),
            data.as_ptr(),
        );
        let ok = Shell_NotifyIconW(op, &item) != 0;
        if op == NIM_ADD && ok {
            item.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &item);
        }
        DestroyIcon(item.hIcon);
        ok
    }
}
pub fn status(level: u8, msg: Option<&str>) {
    LEVEL.store(level, Relaxed);
    if !tray().is_null() {
        icon(NIM_MODIFY, msg);
    }
}
fn action(a: Action) {
    if let Some((tx, ctx, _)) = DATA.get() {
        let _ = tx.send(a);
        unsafe {
            ShowWindowAsync(main_hwnd(), SW_SHOW);
            SetForegroundWindow(main_hwnd());
        }
        ctx.request_repaint();
    }
}
unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            OPEN => action(Action::Panel),
            WM_HOTKEY => action(Action::Toggle),
            KEY => {
                UnregisterHotKey(hwnd, 1);
                if wp != 0
                    && RegisterHotKey(hwnd, 1, MOD_WIN | MOD_SHIFT | MOD_NOREPEAT, wp as u32) == 0
                    && let Some((tx, ctx, _)) = DATA.get()
                {
                    let _ = tx.send(Action::KeyError);
                    ctx.request_repaint();
                }
            }
            CLICK => match lp as u32 & 0xffff {
                NIN_SELECT | 0x401 => action(Action::Toggle),
                NIN_BALLOONUSERCLICK => action(Action::Panel),
                WM_CONTEXTMENU => {
                    let menu = CreatePopupMenu();
                    let labels = if PL.load(Relaxed) {
                        [
                            "Pełna mapa",
                            "Testuj ostatni nośnik",
                            "Ustawienia",
                            "Zakończ",
                        ]
                    } else {
                        ["Full map", "Test latest drive", "Settings", "Quit"]
                    };
                    for (i, s) in labels.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING, i + 1, wide(s).as_ptr());
                    }
                    let mut p = zeroed::<POINT>();
                    GetCursorPos(&mut p);
                    SetForegroundWindow(hwnd);
                    let choice = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        p.x,
                        p.y,
                        0,
                        hwnd,
                        null(),
                    );
                    DestroyMenu(menu);
                    match choice {
                        1 => action(Action::Map),
                        2 => action(Action::Test),
                        3 => action(Action::Settings),
                        4 => action(Action::Quit),
                        _ => {}
                    }
                }
                _ => {}
            },
            WM_DESTROY => {
                icon(NIM_DELETE, None);
                PostQuitMessage(0);
            }
            _ if DATA.get().is_some_and(|d| msg == d.2) => {
                icon(NIM_ADD, None);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}
pub fn configure(settings: &storage::Settings) {
    PL.store(settings.polish, Relaxed);
    let key = settings
        .hotkey
        .bytes()
        .next()
        .filter(u8::is_ascii_alphabetic)
        .map(|k| k.to_ascii_uppercase())
        .unwrap_or_default();
    if !tray().is_null() {
        unsafe {
            PostMessageW(tray(), KEY, key as _, 0);
        }
    }
}
pub fn start(
    cc: &eframe::CreationContext<'_>,
    tx: Sender<Action>,
    settings: &storage::Settings,
) -> bool {
    let Ok(handle) = cc.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return false;
    };
    MAIN.store(win.hwnd.get(), Relaxed);
    let ctx = cc.egui_ctx.clone();
    let (ready, rx) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = DATA.set((tx, ctx, RegisterWindowMessageW(w!("TaskbarCreated"))));
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("USBscape.Tray.1"),
            ..zeroed()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.lpszClassName,
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        TRAY.store(hwnd as _, Relaxed);
        let ok = !hwnd.is_null() && icon(NIM_ADD, None);
        let _ = ready.send(ok);
        if !ok {
            return;
        }
        let mut msg = zeroed::<MSG>();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    let ok = rx.recv().unwrap_or(false);
    configure(settings);
    ok
}
