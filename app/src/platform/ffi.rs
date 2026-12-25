//! The tray icon lives in a native window with its own thread and message loop,
//! so it works while no other window exists.
use crate::{Action, Mail, Msg, glass::Shot};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    mem::zeroed,
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, Ordering::Relaxed},
        mpsc::{self, Receiver, RecvTimeoutError, TryRecvError},
    },
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Globalization::GetUserDefaultUILanguage,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            Com::CoTaskMemFree,
            LibraryLoader::GetModuleHandleW,
            Memory::{GetProcessHeap, HeapCompact},
            Power::*,
            Registry::*,
            SystemInformation::GetSystemDirectoryW,
            Threading::{
                CreateEventW, CreateMutexW, GetCurrentProcess, INFINITE, SetEvent,
                SetProcessWorkingSetSize,
            },
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
const CLICK: u32 = WM_APP + 10;
const OPEN: u32 = WM_APP + 11;
const KEY: u32 = WM_APP + 12;
/// Lets test scripts take pictures of the window.
const SHOW: u32 = WM_APP + 13;
static DATA: OnceLock<(Mail, u32)> = OnceLock::new();
static TRAY: AtomicIsize = AtomicIsize::new(0);
static PL: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicU8 = AtomicU8::new(0);
fn tray() -> HWND {
    TRAY.load(Relaxed) as HWND
}
pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn fill(out: &mut [u16], s: &str) {
    let n = out.len() - 1;
    for (a, b) in out[..n].iter_mut().zip(s.encode_utf16()) {
        *a = b
    }
}
/// Every coordinate below is in real pixels, also before the first window.
pub fn prepare() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
/// Signals that a message is waiting.
fn event() -> HANDLE {
    static EVENT: OnceLock<isize> = OnceLock::new();
    *EVENT.get_or_init(|| unsafe { CreateEventW(null(), 0, 0, null()) as _ }) as _
}
pub fn wake() {
    unsafe {
        SetEvent(event());
    }
}
/// Wait for a message with no window open. The event loop library keeps a
/// hidden window on this thread, so broadcasts from other programs still have
/// to be answered. Posted messages stay queued for the next real window.
pub fn wait<T>(inbox: &Receiver<T>, limit: Option<Duration>) -> Result<T, RecvTimeoutError> {
    let end = limit.map(|d| Instant::now() + d);
    loop {
        match inbox.try_recv() {
            Ok(m) => return Ok(m),
            Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
            Err(TryRecvError::Empty) => {}
        }
        let left = match end.map(|e| e.saturating_duration_since(Instant::now())) {
            Some(d) if d.is_zero() => return Err(RecvTimeoutError::Timeout),
            Some(d) => d.as_millis() as u32 + 1,
            None => INFINITE,
        };
        unsafe {
            let kinds = QS_SENDMESSAGE | QS_POSTMESSAGE;
            MsgWaitForMultipleObjectsEx(1, &event(), left, kinds, 0);
            let mut msg = zeroed::<MSG>();
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            // Programs that close others may ask the hidden window of the library.
            if PeekMessageW(&mut msg, null_mut(), WM_CLOSE, WM_CLOSE, PM_REMOVE) != 0 {
                action(Action::Quit)
            }
        }
    }
}
/// Work area of the main screen in points.
pub fn room() -> egui::Vec2 {
    unsafe {
        let mut r = zeroed::<RECT>();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0) == 0 {
            return egui::Vec2::INFINITY;
        }
        let scale = GetDpiForSystem().max(96) as f32 / 96.;
        egui::vec2((r.right - r.left) as f32, (r.bottom - r.top) as f32) / scale
    }
}
pub fn first() -> bool {
    unsafe {
        // Intentionally keep the single-instance mutex until process exit.
        let mutex = CreateMutexW(null(), 0, w!("Local\\USBscape.Instance.1"));
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let hwnd = FindWindowW(w!("USBscape.Tray.1"), null());
            if !hwnd.is_null() {
                // Let the running copy come to the front.
                AllowSetForegroundWindow(ASFW_ANY);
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
    // The shell asks for elevation when the account needs it.
    unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("devmgmt.msc"),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
/// The properties of one device, the same window that Device Manager opens.
pub fn properties(instance: &str) {
    if instance.contains(['"', '\0']) {
        return;
    }
    unsafe {
        // The full path, so that no other file of this name can be started.
        let mut dir = [0; 260];
        let n = GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as _) as usize;
        let Some(dir) = dir.get(..n).filter(|d| !d.is_empty()) else {
            return;
        };
        let file = wide(&format!("{}\\rundll32.exe", String::from_utf16_lossy(dir)));
        let what = wide(&format!(
            "devmgr.dll,DeviceProperties_RunDLL /DeviceID \"{instance}\""
        ));
        ShellExecuteW(
            null_mut(),
            w!("open"),
            file.as_ptr(),
            what.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
/// The longest pause between two clicks that Windows takes for a double click.
pub fn double_click() -> Duration {
    Duration::from_millis(unsafe { GetDoubleClickTime() }.into())
}
/// Screen rectangle of the panel or toast, and what part of it is visible.
struct Spot {
    window: RECT,
    pane: RECT,
    neck: Option<RECT>,
    scale: f32,
}
static SPOT: Mutex<Option<Spot>> = Mutex::new(None);
static VIEW: AtomicIsize = AtomicIsize::new(0);

fn grow(r: RECT, by: i32) -> RECT {
    RECT {
        left: r.left - by,
        top: r.top - by,
        right: r.right + by,
        bottom: r.bottom + by,
    }
}
fn both(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}
fn cut(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    }
}
/// Next to the tray icon, inside the work area. `size` is in points.
fn layout(icon: RECT, screen: RECT, work: RECT, scale: f32, size: [f32; 2], panel: bool) -> Spot {
    let px = |v: f32| (v * scale).round() as i32;
    let gap = px(12.);
    let w = px(size[0]).min(work.right - work.left - 2 * gap);
    let h = px(size[1]).min(work.bottom - work.top - 2 * gap);
    let (cx, cy) = ((icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2);
    let left = (cx - w * 3 / 4)
        .min(work.right - gap - w)
        .max(work.left + gap);
    let top = (cy - h / 2).min(work.bottom - gap - h).max(work.top + gap);
    let pane = RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    };
    // With the icon in the overflow window or a side taskbar there is no neck.
    let above = cy < work.top || cy >= work.bottom;
    let inside = cx > left + px(50.) && cx < left + w - px(50.);
    let neck = (panel && above && inside).then(|| {
        let half = (icon.right - icon.left) / 2 + px(14.);
        let column = RECT {
            left: cx - half,
            right: cx + half,
            ..grow(icon, px(10.))
        };
        cut(
            both(
                column,
                RECT {
                    left: cx,
                    top: cy,
                    right: cx,
                    bottom: pane.top.max(cy),
                },
            ),
            screen,
        )
    });
    let shadow = cut(grow(pane, px(24.)), work);
    let window = neck.map_or(shadow, |n| both(shadow, n));
    Spot {
        window,
        pane,
        neck,
        scale,
    }
}
pub fn place(surface: crate::Surface) -> crate::Place {
    let panel = surface == crate::Surface::Panel;
    unsafe {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as _,
            hWnd: tray(),
            uID: 1,
            ..zeroed()
        };
        let mut icon = zeroed::<RECT>();
        let mut found = !tray().is_null() && Shell_NotifyIconGetRect(&id, &mut icon) == 0;
        found &= icon.right > icon.left;
        if !found || !panel {
            let (x, y) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            icon = RECT {
                left: x - 1,
                top: y - 1,
                right: x,
                bottom: y,
            }
        }
        let at = POINT {
            x: icon.left,
            y: icon.top,
        };
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..zeroed()
        };
        GetMonitorInfoW(monitor, &mut m);
        let (mut dpi, mut other) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
        let scale = dpi.max(96) as f32 / 96.;
        let size = if panel { crate::PANEL } else { crate::TOAST };
        let spot = layout(icon, m.rcMonitor, m.rcWork, scale, size, panel && found);
        let w = spot.window;
        let points = |r: RECT| {
            let v = |v: i32, from: i32| (v - from) as f32 / scale;
            egui::Rect::from_min_max(
                egui::pos2(v(r.left, w.left), v(r.top, w.top)),
                egui::pos2(v(r.right, w.left), v(r.bottom, w.top)),
            )
        };
        let place = crate::Place {
            size: points(w).size(),
            pane: points(spot.pane),
            icon: spot.neck.map(|_| points(icon)),
            corner: Some(egui::vec2(w.left as f32, w.top as f32)),
            behind: screenshot(w),
        };
        if let Ok(mut s) = SPOT.lock() {
            *s = Some(spot)
        }
        place
    }
}
/// Copies of a part of the screen. The bitmap is kept between copies.
struct Camera {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    size: [i32; 2],
}
impl Camera {
    fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let mut info = zeroed::<BITMAPINFO>();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                size: [w, h],
            })
        }
    }
    /// The pixels are valid until the next call.
    fn take(&mut self, x: i32, y: i32) -> Option<&[[u8; 4]]> {
        let [w, h] = self.size;
        unsafe {
            let screen = GetDC(null_mut());
            let ok = BitBlt(self.dc, 0, 0, w, h, screen, x, y, SRCCOPY) != 0;
            ReleaseDC(null_mut(), screen);
            GdiFlush();
            ok.then(|| std::slice::from_raw_parts(self.bits.cast(), (w * h) as usize))
        }
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
fn shot(origin: [i32; 2], size: [i32; 2], pixels: &[[u8; 4]]) -> Shot {
    let pixels = pixels
        .iter()
        .map(|p| egui::Color32::from_rgb(p[2], p[1], p[0]))
        .collect();
    Shot {
        origin,
        image: egui::ColorImage::new(size.map(|v| v as usize), pixels),
    }
}
/// The desktop where the window is about to open. It stays in memory and
/// is dropped with the window.
fn screenshot(r: RECT) -> Option<Shot> {
    let size = [r.right - r.left, r.bottom - r.top];
    let mut camera = Camera::new(size[0], size[1])?;
    let pixels = camera.take(r.left, r.top)?;
    Some(shot([r.left, r.top], size, pixels))
}
/// The latest picture of the desktop under the window.
static LATEST: Mutex<Option<Shot>> = Mutex::new(None);
/// Which watching thread is current. Any other one ends.
static WATCH: AtomicU32 = AtomicU32::new(0);
/// Set to let other programs see the window for a moment.
static POSE: AtomicBool = AtomicBool::new(false);
pub fn latest() -> Option<Shot> {
    LATEST.lock().ok()?.take()
}
fn exclude(hwnd: HWND, on: bool) -> bool {
    let how = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    unsafe { SetWindowDisplayAffinity(hwnd, how) != 0 }
}
/// Follow what happens under the window while it is open. The window leaves
/// itself out of screen captures, so the picture holds only what is below it.
/// Every picture costs a copy of that part of the screen, so `pace` limits them.
pub fn live(on: bool, pace: crate::Pace, mail: &Mail) {
    let turn = WATCH.fetch_add(1, Relaxed) + 1;
    let view = VIEW.load(Relaxed);
    if view == 0 {
        return;
    }
    // Windows before 10 version 2004 cannot do this.
    if !on || !exclude(view as HWND, true) {
        exclude(view as HWND, false);
        return;
    }
    let mail = mail.clone();
    std::thread::spawn(move || watch(view as HWND as isize, turn, pace, mail));
}
fn watch(view: isize, turn: u32, pace: crate::Pace, mail: Mail) {
    const TICK: Duration = Duration::from_millis(25);
    let hwnd = view as HWND;
    let (quickest, slowest) = match pace {
        crate::Pace::Panel => (TICK * 2, Duration::from_millis(150)),
        crate::Pace::Window => (TICK * 4, Duration::from_millis(200)),
        crate::Pace::Calm => (TICK * 6, Duration::from_millis(500)),
    };
    let (mut camera, mut last) = (None::<Camera>, Vec::<[u8; 4]>::new());
    let mut seen = [0; 2];
    let mut pause = quickest;
    // The exclusion takes effect with the next picture the system composes.
    let mut due = Instant::now() + TICK * 2;
    let mut posing = None::<Instant>;
    loop {
        std::thread::sleep(TICK);
        if WATCH.load(Relaxed) != turn || unsafe { IsWindow(hwnd) } == 0 {
            return;
        }
        // Someone takes a screenshot, and the window should be on it.
        let held = |k: u16| unsafe { GetAsyncKeyState(i32::from(k)) } < 0;
        let snip = held(VK_LWIN) && held(VK_SHIFT) && held(u16::from(b'S'));
        if held(VK_SNAPSHOT) || snip || POSE.swap(false, Relaxed) {
            exclude(hwnd, false);
            posing = Some(Instant::now() + Duration::from_secs(12));
        }
        if let Some(end) = posing {
            if Instant::now() < end {
                continue;
            }
            posing = None;
            exclude(hwnd, true);
            due = Instant::now() + TICK * 2;
        }
        if Instant::now() < due || unsafe { IsIconic(hwnd) } != 0 {
            continue;
        }
        let (mut r, mut at) = unsafe { (zeroed::<RECT>(), zeroed::<POINT>()) };
        unsafe {
            GetClientRect(hwnd, &mut r);
            ClientToScreen(hwnd, &mut at);
        }
        // A margin, so that a moving window has something to show meanwhile.
        let m = 48;
        let origin = [at.x - m, at.y - m];
        let size = [r.right + 2 * m, r.bottom + 2 * m];
        if camera.as_ref().is_none_or(|c| c.size != size) {
            camera = Camera::new(size[0], size[1])
        }
        let start = Instant::now();
        let pixels = camera.as_mut().and_then(|c| c.take(origin[0], origin[1]));
        let Some(pixels) = pixels else {
            due = start + slowest;
            continue;
        };
        if seen == origin && last == pixels {
            pause = (pause * 3 / 2).min(slowest);
        } else {
            // A moving window needs the next piece of the desktop soon.
            pause = if seen == origin { quickest } else { TICK * 2 };
            seen = origin;
            last.clear();
            last.extend_from_slice(pixels);
            if let Ok(mut s) = LATEST.lock() {
                // Nobody would pick it up after the window is closed.
                if WATCH.load(Relaxed) != turn {
                    return;
                }
                *s = Some(shot(origin, size, pixels))
            }
            mail.poke();
        }
        // Never spend more than a fifth of the time on this.
        due = start + pause.max(start.elapsed() * 5);
    }
}
/// Clip the window to the panel, its shadow and the drop over the icon, or to
/// the panel alone while it is pinned.
pub fn pin(on: bool) {
    let hwnd = VIEW.load(Relaxed) as HWND;
    let Ok(guard) = SPOT.lock() else { return };
    let Some(s) = guard.as_ref().filter(|_| !hwnd.is_null()) else {
        return;
    };
    let (x, y) = (s.window.left, s.window.top);
    unsafe {
        let p = s.pane;
        let region = if on {
            let d = (68. * s.scale) as i32;
            CreateRoundRectRgn(
                p.left - x,
                p.top - y,
                p.right - x + 1,
                p.bottom - y + 1,
                d,
                d,
            )
        } else {
            let m = (24. * s.scale) as i32;
            let r = grow(p, m);
            let all = CreateRectRgn(r.left - x, r.top - y, r.right - x, r.bottom - y);
            if let Some(n) = s.neck {
                let neck = CreateRectRgn(n.left - x, n.top - y, n.right - x, n.bottom - y);
                CombineRgn(all, all, neck, RGN_OR);
                DeleteObject(neck);
            }
            all
        };
        // The system owns the region from here on.
        SetWindowRgn(hwnd, region, 1);
    }
}
static BEFORE: AtomicIsize = AtomicIsize::new(0);
/// The window library writes its own styles whenever it shows the window, so
/// they are corrected on the way in: no taskbar button, not in Alt+Tab.
unsafe extern "system" fn flyout_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_STYLECHANGING && wp as i32 == GWL_EXSTYLE && lp != 0 {
            let s = &mut *(lp as *mut STYLESTRUCT);
            s.styleNew = s.styleNew & !WS_EX_APPWINDOW | WS_EX_TOOLWINDOW;
            if TOAST.load(Relaxed) {
                s.styleNew |= WS_EX_NOACTIVATE
            }
        }
        let before = std::mem::transmute::<isize, WNDPROC>(BEFORE.load(Relaxed));
        CallWindowProcW(before, hwnd, msg, wp, lp)
    }
}
static TOAST: AtomicBool = AtomicBool::new(false);
/// Whether the current window is still kept from the eyes, see `cover`.
static COVERED: AtomicBool = AtomicBool::new(false);
/// Which covering is current. The time limit of an older one means nothing.
static COVER: AtomicU32 = AtomicU32::new(0);
fn cloak(hwnd: HWND, on: bool) {
    let on = i32::from(on);
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as _, (&raw const on).cast(), 4);
    }
}
/// The window library shows a window after drawing it once, but the system may
/// drop a picture that was drawn while the window was hidden. It would then
/// appear empty for a moment. A cloaked window counts as shown and is composed
/// like any other, only nobody sees it.
fn cover(hwnd: HWND) {
    let turn = COVER.fetch_add(1, Relaxed) + 1;
    COVERED.store(true, Relaxed);
    cloak(hwnd, true);
    // Whatever goes wrong with drawing, the window must not stay out of sight.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        if COVER.load(Relaxed) == turn {
            uncover()
        }
    });
}
pub fn covered() -> bool {
    COVERED.load(Relaxed)
}
pub fn uncover() {
    if COVERED.swap(false, Relaxed) {
        // Wait until everything drawn so far is on its way to the screen.
        unsafe { DwmFlush() };
        cloak(VIEW.load(Relaxed) as HWND, false)
    }
}
/// Move the panel to its place, or below all screens while it waits. A hidden
/// window would not be drawn at all, one out there is.
fn put(hwnd: HWND, r: RECT, away: bool) {
    let top = if away {
        unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) + GetSystemMetrics(SM_CYVIRTUALSCREEN) + 200 }
    } else {
        r.top
    };
    // Moving to a screen with another scale makes winit resize the window, so
    // the exact size is set again once it is there.
    for _ in 0..2 {
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                r.left,
                top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE,
            );
        }
    }
}
fn spot() -> Option<RECT> {
    Some(SPOT.lock().ok()?.as_ref()?.window)
}
/// Take the panel away without destroying it.
pub fn park() {
    let hwnd = VIEW.load(Relaxed) as HWND;
    WATCH.fetch_add(1, Relaxed);
    COVER.fetch_add(1, Relaxed);
    COVERED.store(false, Relaxed);
    latest();
    cloak(hwnd, true);
    exclude(hwnd, false);
    unsafe {
        // Hiding it gives the keyboard back to the window from before.
        ShowWindow(hwnd, SW_HIDE);
        if let Some(r) = spot() {
            put(hwnd, r, true)
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}
/// Bring it to the place found last, still covered. False if its size changed.
pub fn unpark() -> bool {
    let hwnd = VIEW.load(Relaxed) as HWND;
    let Some(r) = spot() else { return false };
    let shape = || unsafe {
        let mut r = zeroed::<RECT>();
        GetWindowRect(hwnd, &mut r);
        (r.right - r.left, r.bottom - r.top, GetDpiForWindow(hwnd))
    };
    let before = shape();
    cover(hwnd);
    put(hwnd, r, false);
    pin(false);
    before == shape()
}
pub fn style(cc: &eframe::CreationContext<'_>, surface: crate::Surface, parked: bool) {
    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get() as HWND;
    VIEW.store(win.hwnd.get(), Relaxed);
    if parked {
        cloak(hwnd, true)
    } else {
        cover(hwnd)
    }
    unsafe {
        let flyout = surface != crate::Surface::Window;
        let corner = if flyout {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            (&raw const corner).cast(),
            4,
        );
        if !flyout {
            return;
        }
        TOAST.store(surface == crate::Surface::Toast, Relaxed);
        BEFORE.store(GetWindowLongPtrW(hwnd, GWLP_WNDPROC), Relaxed);
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, flyout_proc as *const () as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, GetWindowLongPtrW(hwnd, GWL_EXSTYLE));
        let Some(r) = spot() else { return };
        put(hwnd, r, parked);
    }
    pin(false);
}
/// The window library only queues the destruction of a window, and with no
/// event loop running nobody would read that queue.
pub fn close() {
    WATCH.fetch_add(1, Relaxed);
    COVER.fetch_add(1, Relaxed);
    COVERED.store(false, Relaxed);
    latest();
    let hwnd = VIEW.swap(0, Relaxed) as HWND;
    unsafe {
        if !hwnd.is_null() && IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
}
pub fn accepts_toast() -> bool {
    let mut state = 0;
    // Quiet during games, presentations and full-screen video.
    unsafe { SHQueryUserNotificationState(&mut state) != 0 || state == QUNS_ACCEPTS_NOTIFICATIONS }
}
pub fn trim() {
    unsafe {
        HeapCompact(GetProcessHeap(), 0);
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
pub fn reveal(path: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}
pub fn pictures() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut p) == 0;
        let path = (ok && !p.is_null()).then(|| {
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, n)).into()
        });
        CoTaskMemFree(p.cast());
        path
    }
}
/// Kept for a while after the last window closes, so that the next one opens
/// without waiting for the driver.
pub struct Gpu {
    setup: egui_wgpu::WgpuSetupExisting,
    lost: Arc<AtomicBool>,
}
/// Set by the driver when the device in use is gone.
static GONE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// The graphics card was reset, so a waiting window cannot draw any more.
pub fn lost() -> bool {
    let gone = GONE.lock().ok();
    gone.is_some_and(|g| g.as_ref().is_some_and(|g| g.load(Relaxed)))
}
/// Maker and model of the graphics card that the main screen is plugged into.
fn screen_card() -> Option<(u32, u32)> {
    (0..16).find_map(|i| unsafe {
        let mut d = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as _,
            ..zeroed()
        };
        let main = EnumDisplayDevicesW(null(), i, &mut d, 0) != 0
            && d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0;
        main.then(|| card(&String::from_utf16_lossy(&d.DeviceID)))?
    })
}
/// From a name like `PCI\VEN_10DE&DEV_2C05&SUBSYS_...`.
fn card(id: &str) -> Option<(u32, u32)> {
    let part = |name| {
        let (_, rest) = id.split_once(name)?;
        u32::from_str_radix(rest.get(..4)?, 16).ok()
    };
    Some((part("VEN_")?, part("DEV_")?))
}
/// How often the screen under the window shows a picture, in hertz.
pub fn hertz() -> Option<u32> {
    static LAST: Mutex<(isize, u32)> = Mutex::new((0, 0));
    let hwnd = VIEW.load(Relaxed) as HWND;
    if hwnd.is_null() {
        return None;
    }
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut last = LAST.lock().ok()?;
        if last.0 != monitor as isize {
            let mut m = zeroed::<MONITORINFOEXW>();
            m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as _;
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as _,
                ..zeroed()
            };
            let known = GetMonitorInfoW(monitor, (&raw mut m).cast()) != 0
                && EnumDisplaySettingsW(m.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0;
            *last = (
                monitor as isize,
                if known { mode.dmDisplayFrequency } else { 0 },
            );
        }
        // 0 and 1 stand for the default of the hardware.
        Some(last.1).filter(|v| *v > 1)
    }
}
fn connect() -> Option<Gpu> {
    use egui_wgpu::wgpu::*;
    let screen = screen_card();
    [
        (Backends::DX12, false),
        (Backends::VULKAN, false),
        (Backends::DX12, true),
    ]
    .into_iter()
    .find_map(|(backends, software)| {
        let instance = Instance::new(&InstanceDescriptor {
            backends,
            ..Default::default()
        });
        // On another card than the screen's every picture would have to be copied
        // over. In a desktop computer that other one is also the weakest.
        let near = instance.enumerate_adapters(backends).into_iter().find(|a| {
            let i = a.get_info();
            !software && screen == Some((i.vendor, i.device))
        });
        pollster::block_on(async {
            let options = RequestAdapterOptions {
                power_preference: PowerPreference::LowPower,
                force_fallback_adapter: software,
                compatible_surface: None,
            };
            let adapter = match near {
                Some(a) => a,
                None => instance.request_adapter(&options).await.ok()?,
            };
            let (device, queue) = adapter
                .request_device(&DeviceDescriptor {
                    required_limits: Limits {
                        max_texture_dimension_2d: 8192,
                        ..Limits::downlevel_defaults()
                    },
                    memory_hints: MemoryHints::MemoryUsage,
                    ..Default::default()
                })
                .await
                .ok()?;
            let lost = Arc::new(AtomicBool::new(false));
            let flag = lost.clone();
            device.set_device_lost_callback(move |_, _| flag.store(true, Relaxed));
            let setup = egui_wgpu::WgpuSetupExisting {
                instance,
                adapter,
                device,
                queue,
            };
            Some(Gpu { setup, lost })
        })
    })
}
pub fn gpu(gpu: &mut Option<Gpu>) -> egui_wgpu::WgpuConfiguration {
    if gpu.as_ref().is_some_and(|g| g.lost.load(Relaxed)) {
        *gpu = None
    }
    if gpu.is_none() {
        *gpu = connect()
    }
    let mut config = egui_wgpu::WgpuConfiguration::default();
    if let Ok(mut gone) = GONE.lock() {
        *gone = gpu.as_ref().map(|g| g.lost.clone())
    }
    if let Some(g) = gpu {
        config.wgpu_setup = egui_wgpu::WgpuSetup::Existing(g.setup.clone())
    }
    config
}
fn icon(op: u32) -> bool {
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
        if op != NIM_DELETE && ok {
            item.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &item);
        }
        DestroyIcon(item.hIcon);
        ok
    }
}
/// Explorer may not be ready yet at sign-in or right after a restart.
fn add() {
    unsafe {
        if icon(NIM_MODIFY) || icon(NIM_ADD) {
            KillTimer(tray(), 1);
        } else {
            SetTimer(tray(), 1, 3000, None);
        }
    }
}
/// Remove the icon, which would otherwise stay until the pointer touches it.
pub fn stop() {
    if !tray().is_null() {
        icon(NIM_DELETE);
    }
}
pub fn status(level: u8) {
    if LEVEL.swap(level, Relaxed) != level && !tray().is_null() {
        icon(NIM_MODIFY);
    }
}
fn action(a: Action) {
    if let Some((mail, _)) = DATA.get() {
        mail.send(Msg::Do(a));
    }
}
unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            OPEN => action(Action::Map),
            SHOW => POSE.store(true, Relaxed),
            // An installer or the end of the session.
            WM_CLOSE => action(Action::Quit),
            WM_ENDSESSION if wp != 0 => action(Action::Quit),
            WM_TIMER => add(),
            WM_HOTKEY => action(Action::Toggle),
            KEY => {
                UnregisterHotKey(hwnd, 1);
                if wp != 0
                    && RegisterHotKey(hwnd, 1, MOD_WIN | MOD_SHIFT | MOD_NOREPEAT, wp as u32) == 0
                {
                    action(Action::KeyError)
                }
            }
            CLICK => match lp as u32 & 0xffff {
                NIN_SELECT | 0x401 => action(Action::Toggle),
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
                icon(NIM_DELETE);
                PostQuitMessage(0);
            }
            _ if DATA.get().is_some_and(|d| msg == d.1) => add(),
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
pub fn start(mail: &Mail, settings: &storage::Settings) -> bool {
    let mail = mail.clone();
    let (ready, rx) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = DATA.set((mail, RegisterWindowMessageW(w!("TaskbarCreated"))));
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
        let _ = ready.send(!hwnd.is_null());
        if hwnd.is_null() {
            return;
        }
        add();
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

#[cfg(test)]
mod tests {
    use super::*;
    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    #[test]
    fn the_name_of_a_card_tells_its_maker_and_model() {
        let id = "PCI\\VEN_10DE&DEV_2C05&SUBSYS_53361462&REV_A1";
        assert_eq!(card(id), Some((0x10DE, 0x2C05)));
        assert_eq!(card("ROOT\\BasicDisplay"), None);
    }
    #[test]
    fn panel_stays_on_screen_and_grows_from_the_icon() {
        let screen = r(0, 0, 1920, 1080);
        // Taskbar at the bottom, icon near the clock.
        let icon = r(1700, 1036, 1724, 1076);
        let s = layout(icon, screen, r(0, 0, 1920, 1032), 1., [720., 596.], true);
        assert_eq!((s.pane.right, s.pane.bottom), (1892, 1020));
        let n = s.neck.unwrap();
        assert!(n.left < 1700 && n.right > 1724 && n.bottom == 1080);
        assert!(s.window.bottom == 1080 && s.window.right <= 1920);
        // Icon in the overflow window, above the taskbar.
        let s = layout(
            r(1700, 900, 1724, 940),
            screen,
            r(0, 0, 1920, 1032),
            1.,
            [720., 596.],
            true,
        );
        assert!(s.neck.is_none());
        // A small screen at 150%.
        let small = r(0, 0, 1366, 768);
        let work = r(0, 0, 1366, 708);
        let s = layout(
            r(1200, 710, 1236, 766),
            small,
            work,
            1.5,
            [720., 596.],
            true,
        );
        assert!(s.pane.top >= 0 && s.pane.bottom <= 708 && s.pane.left >= 0);
    }
}
