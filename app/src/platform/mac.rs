//! macOS: the icon in the menu bar with the panel under it, notifications in a
//! window of our own, and starting with the system.
use super::{
    desktop::{answer_the_door, escape, update},
    spot::{RECT, layout},
};
use crate::{Action, Line, Mail, Msg, Place, Surface};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventMask, NSEventModifierFlags,
    NSEventType, NSImage, NSMenu, NSMenuItem, NSScreen, NSStatusBar, NSStatusItem,
    NSStatusWindowLevel, NSVariableStatusItemLength, NSView, NSWindowCollectionBehavior,
    NSWorkspace,
};
use objc2_foundation::{
    NSAppleEventManager, NSData, NSLocale, NSPoint, NSProcessInfo, NSRect, NSSize, NSString,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};

/// The system blends our windows with the desktop, so a panel needs no picture
/// of it. Taking one would ask for the right to record the screen.
pub const SHEER: bool = true;

pub fn panels() -> bool {
    true
}
pub fn polish() -> bool {
    let first = NSLocale::preferredLanguages().firstObject();
    first.is_some_and(|l| l.to_string().starts_with("pl"))
}
/// The window library already tells.
pub fn dark() -> Option<bool> {
    None
}
pub fn double_click() -> Duration {
    Duration::from_secs_f64(NSEvent::doubleClickInterval().clamp(0.1, 5.))
}

struct Ears {
    mail: Mail,
    polish: Cell<bool>,
}
define_class!(
    /// Receives clicks on the icon and in its menu.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ears]
    struct Target;

    impl Target {
        #[unsafe(method(click:))]
        fn click(&self, _: Option<&AnyObject>) {
            let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
            let second = event.is_some_and(|e| {
                e.r#type() == NSEventType::RightMouseDown
                    || e.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if second {
                self.menu()
            } else {
                self.send(Action::Toggle)
            }
        }
        #[unsafe(method(pick:))]
        fn pick(&self, item: &NSMenuItem) {
            if let Some(a) = usize::try_from(item.tag()).ok().and_then(|i| CHOICES.get(i)) {
                self.send(*a)
            }
        }
        /// The program was started again, or its icon in the Dock was clicked.
        #[unsafe(method(reopen:reply:))]
        fn reopen(&self, _: Option<&AnyObject>, _: Option<&AnyObject>) {
            // A new version sends this copy away.
            match update() {
                Some(new) => drop(std::process::Command::new(new).spawn()),
                None => self.send(Action::Map),
            }
        }
    }
    unsafe impl NSObjectProtocol for Target {}
);
const CHOICES: [Action; 4] = [Action::Map, Action::Test, Action::Settings, Action::Quit];
impl Target {
    fn new(mail: Mail, polish: bool, mtm: MainThreadMarker) -> Retained<Self> {
        let polish = Cell::new(polish);
        let this = Self::alloc(mtm).set_ivars(Ears { mail, polish });
        unsafe { msg_send![super(this), init] }
    }
    fn send(&self, a: Action) {
        self.ivars().mail.send(Msg::Do(a));
    }
    fn menu(&self) {
        let mtm = self.mtm();
        let names = if self.ivars().polish.get() {
            [
                "Pełna mapa",
                "Testuj ostatni nośnik",
                "Ustawienia",
                "Zakończ",
            ]
        } else {
            ["Full map", "Test latest drive", "Settings", "Quit"]
        };
        let menu = NSMenu::new(mtm);
        for (i, name) in names.iter().enumerate() {
            let (name, no_key) = (NSString::from_str(name), NSString::new());
            unsafe {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &name,
                    Some(sel!(pick:)),
                    &no_key,
                );
                item.setTarget(Some(self));
                item.setTag(i as _);
                menu.addItem(&item)
            }
        }
        // The loan must end before the menu opens, it stays there for a while.
        let button = ICON.with_borrow(|i| i.as_ref().and_then(|i| i.item.button(mtm)));
        if let Some(b) = button {
            let below = NSPoint::new(0., b.bounds().size.height + 5.);
            menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(&b));
        }
    }
}
struct Icon {
    item: Retained<NSStatusItem>,
    /// Nothing else keeps it alive.
    target: Retained<Target>,
}
thread_local! {
    static ICON: RefCell<Option<Icon>> = const { RefCell::new(None) };
    static LEVEL: Cell<u8> = const { Cell::new(0) };
}
/// The icon can only be made once the system has finished launching us.
static ORDER: Mutex<Option<(Mail, bool)>> = Mutex::new(None);

pub fn start(mail: &Mail, settings: &storage::Settings) -> bool {
    answer_the_door(mail);
    if let Ok(mut order) = ORDER.lock() {
        *order = Some((mail.clone(), settings.polish))
    }
    true
}
/// The event loop is running now, with the given window or without any.
pub fn settle(surface: Option<Surface>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let order = ORDER.lock().ok().and_then(|mut o| o.take());
    if let Some((mail, polish)) = order {
        let target = Target::new(mail, polish, mtm);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(b) = item.button(mtm) {
            unsafe {
                b.setTarget(Some(&target));
                b.setAction(Some(sel!(click:)));
            }
            b.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
        }
        // Four letters that name an event of the system: "aevt" and "rapp".
        let (class, id) = (u32::from_be_bytes(*b"aevt"), u32::from_be_bytes(*b"rapp"));
        let events = NSAppleEventManager::sharedAppleEventManager();
        unsafe {
            let _: () = msg_send![
                &events,
                setEventHandler: &*target,
                andSelector: sel!(reopen:reply:),
                forEventClass: class,
                andEventID: id,
            ];
        }
        ICON.set(Some(Icon { item, target }));
        draw(mtm)
    }
    let tray = ICON.with_borrow(|i| i.is_some());
    let app = NSApplication::sharedApplication(mtm);
    // In the Dock only while there is a real window.
    let policy = if surface == Some(Surface::Window) || !tray {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    if app.activationPolicy() != policy {
        app.setActivationPolicy(policy);
    }
}
pub fn stop() {
    if let Some(icon) = ICON.take() {
        NSStatusBar::systemStatusBar().removeStatusItem(&icon.item)
    }
}
pub fn status(level: u8, _: impl FnOnce() -> Vec<Line>) {
    if LEVEL.replace(level) != level
        && let Some(mtm) = MainThreadMarker::new()
    {
        draw(mtm)
    }
}
pub fn configure(settings: &storage::Settings) {
    ICON.with_borrow(|i| {
        if let Some(i) = i {
            i.target.ivars().polish.set(settings.polish)
        }
    });
    if let Ok(mut order) = ORDER.lock()
        && let Some(o) = order.as_mut()
    {
        o.1 = settings.polish
    }
}
/// The menu bar draws a plain shape in the colour that fits the desktop. With
/// something to report the icon has its own colours and a badge.
fn draw(mtm: MainThreadMarker) {
    let level = LEVEL.get();
    let button = ICON.with_borrow(|i| i.as_ref().and_then(|i| i.item.button(mtm)));
    let (Some(button), Some(png)) = (button, picture(level)) else {
        return;
    };
    let data = NSData::with_bytes(&png);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        image.setSize(NSSize::new(18., 18.));
        image.setTemplate(level == 0);
        button.setImage(Some(&image));
    }
    button.setToolTip(Some(&NSString::from_str("USBscape")));
}
/// 36 pixels wide, as a PNG file.
fn picture(level: u8) -> Option<Vec<u8>> {
    let i = crate::icon(level, if level == 0 { 48 } else { 36 });
    let mut all = image::RgbaImage::from_raw(i.width, i.height, i.rgba)?;
    if level == 0 {
        // Only the white sign, without the blue plate and its margin.
        all = image::imageops::crop_imm(&all, 6, 6, 36, 36).to_image();
        for p in all.pixels_mut() {
            let white = (p.0[0].saturating_sub(30) as f32 / 225. * 255.) as u8;
            p.0 = [0, 0, 0, white.min(p.0[3])]
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    all.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// Read by the system when the person signs in.
pub fn autostart(on: bool) -> bool {
    const NAME: &str = "com.github.PiotrSmola.USBscape";
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return false;
    };
    let dir = home.join("Library/LaunchAgents");
    let file = dir.join(format!("{NAME}.plist"));
    if !on {
        return std::fs::remove_file(&file).is_ok() || !file.exists();
    }
    let exe = std::env::current_exe().ok();
    let Some(exe) = exe.as_ref().and_then(|e| e.to_str()) else {
        return false;
    };
    // Opened from the disk image or from the downloads, where the system runs a
    // copy that is gone later.
    if exe.starts_with("/Volumes/") || exe.contains("/AppTranslocation/") {
        return false;
    }
    std::fs::create_dir_all(&dir).is_ok() && std::fs::write(file, agent(NAME, exe)).is_ok()
}
fn agent(name: &str, exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{name}</string>
  <key>ProgramArguments</key>
  <array><string>{}</string><string>--background</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
        escape(exe)
    )
}

/// Notifications of the system need a signed program, so there is a window.
pub fn tell(_: &crate::Toast, _: &str) -> bool {
    false
}
pub fn accepts_toast() -> bool {
    true
}
/// Animations, transparency, and power for full effects.
pub fn effects() -> (bool, bool, bool) {
    let space = NSWorkspace::sharedWorkspace();
    let info = NSProcessInfo::processInfo();
    // Known since macOS 12.
    let asks = sel!(isLowPowerModeEnabled);
    let saves = info.respondsToSelector(asks) && info.isLowPowerModeEnabled();
    (
        !space.accessibilityDisplayShouldReduceMotion(),
        !space.accessibilityDisplayShouldReduceTransparency(),
        !saves,
    )
}
/// Give back what the last window needed.
pub fn trim() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    unsafe {
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}
/// The small processor in a laptop with two is enough and saves its battery.
pub fn gpu(gpu: &mut Option<super::Gpu>) -> egui_wgpu::WgpuConfiguration {
    *gpu = Some(super::Gpu);
    let mut config = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(new) = &mut config.wgpu_setup {
        use wgpu::PowerPreference;
        new.power_preference = PowerPreference::from_env().unwrap_or(PowerPreference::LowPower)
    }
    config
}

pub fn close() {}
pub fn seize() {}
pub fn style(cc: &eframe::CreationContext<'_>, surface: Surface, _: bool) {
    settle(Some(surface));
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if surface != Surface::Toast {
        // Without a window in the Dock the system does not do it by itself.
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    }
    if surface == Surface::Window {
        return;
    }
    let Ok(RawWindowHandle::AppKit(handle)) = cc.window_handle().map(|h| h.as_raw()) else {
        return;
    };
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    if let Some(w) = view.window() {
        // Also over a program that fills the whole screen.
        w.setLevel(NSStatusWindowLevel);
        w.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        )
    }
}
pub fn popup(view: egui::ViewportBuilder, p: &Place) -> egui::ViewportBuilder {
    // The panel draws its own shadow.
    let view = view.with_transparent(true).with_has_shadow(false);
    match p.corner {
        Some(c) => view.with_position(c.to_pos2()),
        None => view,
    }
}
pub fn place(surface: Surface) -> Place {
    let size = if surface == Surface::Panel {
        crate::PANEL
    } else {
        crate::TOAST
    };
    // Windows are only ever opened from there.
    let mtm = MainThreadMarker::new().expect("main thread");
    let screens = NSScreen::screens(mtm);
    // Heights are counted from the bottom edge of the first screen.
    let base = screens.firstObject().map_or(0., |s| s.frame().size.height);
    let button = ICON.with_borrow(|i| i.as_ref().and_then(|i| i.item.button(mtm)));
    let holder = button.and_then(|b| b.window());
    let holder = holder.filter(|_| surface == Surface::Panel);
    let screen = holder.as_ref().and_then(|w| w.screen());
    let screen = screen
        .or_else(|| NSScreen::mainScreen(mtm))
        .or_else(|| screens.firstObject());
    let whole = screen.as_ref().map_or(
        NSRect::new(NSPoint::new(0., 0.), NSSize::new(1280., 800.)),
        |s| s.frame(),
    );
    let work = screen.as_ref().map_or(whole, |s| s.visibleFrame());
    let (whole, work) = (flip(whole, base), flip(work, base));
    let corner = RECT {
        left: whole.right,
        top: whole.top,
        right: whole.right,
        bottom: whole.top,
    };
    let icon = holder.map_or(corner, |w| flip(w.frame(), base));
    layout(icon, whole, work, 1., size, false).place(icon, None)
}
/// From the bottom up to the top down.
fn flip(r: NSRect, base: f64) -> RECT {
    let top = base - r.origin.y - r.size.height;
    RECT {
        left: r.origin.x.round() as _,
        top: top.round() as _,
        right: (r.origin.x + r.size.width).round() as _,
        bottom: (top + r.size.height).round() as _,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_are_counted_from_the_top() {
        let bar = NSRect::new(NSPoint::new(1200., 945.), NSSize::new(30., 37.));
        let r = flip(bar, 982.);
        assert_eq!((r.left, r.top, r.right, r.bottom), (1200, 0, 1230, 37));
    }
    #[test]
    fn the_sign_in_the_menu_bar_is_a_plain_shape() {
        let png = picture(0).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (36, 36));
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert!(image.pixels().any(|p| p.0 == [0, 0, 0, 255]));
        assert!(picture(1).is_some());
    }
    #[test]
    fn a_path_with_odd_letters_starts_at_sign_in() {
        let file = agent("a.b", "/Applications/A & B/usbscape");
        assert!(file.contains("<string>/Applications/A &amp; B/usbscape</string>"));
    }
}
