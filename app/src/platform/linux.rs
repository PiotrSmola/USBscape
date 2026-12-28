//! Linux: the icon in the system tray, notifications and preferences over D-Bus,
//! and a panel next to the icon where the display server allows that.
use super::{
    desktop::escape,
    spot::{RECT, cut, layout},
};
use crate::{Action, Line, Mail, Msg, Place, Surface, arg, glass::Shot, pump::screen};
use egui::{Color32, X11WindowType};
use ksni::blocking::{Handle, TrayMethods};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    time::Duration,
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, ImageFormat, InputFocus, PropMode,
    },
    wrapper::ConnectionExt as _,
};
use zbus::{blocking, zvariant::Value};

/// Transparent windows are a matter of luck here, see `picture` instead.
pub const SHEER: bool = false;

pub fn polish() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
        .is_some_and(|s| s.starts_with("pl"))
}
/// Decided by the window library in the same way.
fn wayland() -> bool {
    let set = |k| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET")
}
/// On Wayland no program may choose the place of its window.
pub fn panels() -> bool {
    !wayland()
}

struct Item {
    mail: Mail,
    polish: bool,
    level: u8,
    lines: Vec<Line>,
}
static ITEM: Mutex<Option<Handle<Item>>> = Mutex::new(None);

impl Item {
    fn t(&self, en: &str, pl: &str) -> String {
        if self.polish { pl } else { en }.into()
    }
    fn entry(&self, name: String, a: Action) -> ksni::MenuItem<Self> {
        let activate = move |i: &mut Self| {
            i.mail.send(Msg::Do(a));
        };
        ksni::menu::StandardItem {
            label: name,
            activate: Box::new(activate),
            ..Default::default()
        }
        .into()
    }
}
impl ksni::Tray for Item {
    fn id(&self) -> String {
        "USBscape".into()
    }
    fn title(&self) -> String {
        "USBscape".into()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let icon = |n| {
            let i = crate::icon(self.level, n);
            let mut data = i.rgba;
            for px in data.as_chunks_mut::<4>().0 {
                px.rotate_right(1)
            }
            ksni::Icon {
                width: n as _,
                height: n as _,
                data,
            }
        };
        vec![icon(24), icon(32), icon(64)]
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        let odd = self.lines.iter().filter(|l| l.odd);
        ksni::ToolTip {
            title: "USBscape".into(),
            description: odd.map(|l| escape(&l.text)).collect::<Vec<_>>().join("\n"),
            ..Default::default()
        }
    }
    fn activate(&mut self, _: i32, _: i32) {
        self.mail.send(Msg::Do(Action::Toggle));
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::{MenuItem::Separator, menu::StandardItem};
        let mut all: Vec<ksni::MenuItem<Self>> = Vec::new();
        for line in self.lines.iter().take(12) {
            let port = line.port.clone();
            all.push(
                StandardItem {
                    // An underscore would mark the letter for the keyboard.
                    label: line.text.replace('_', "__"),
                    icon_name: if line.odd { "dialog-warning" } else { "" }.into(),
                    activate: Box::new(move |i: &mut Self| {
                        i.mail.send(Msg::Answer(port.clone(), false));
                    }),
                    ..Default::default()
                }
                .into(),
            )
        }
        if !all.is_empty() {
            all.push(Separator)
        }
        if panels() {
            all.push(self.entry(self.t("Small panel", "Mały panel"), Action::Toggle))
        }
        all.extend([
            self.entry(self.t("Full map", "Pełna mapa"), Action::Map),
            self.entry(
                self.t("Test latest drive", "Testuj ostatni nośnik"),
                Action::Test,
            ),
            self.entry(self.t("Settings", "Ustawienia"), Action::Settings),
            Separator,
            self.entry(self.t("Quit", "Zakończ"), Action::Quit),
        ]);
        all
    }
}
/// False when the desktop has no place for icons. The program then ends with
/// its window.
pub fn start(mail: &Mail, settings: &storage::Settings) -> bool {
    super::answer_the_door(mail);
    speak(mail.clone());
    // At sign-in the panel of the desktop can take a while.
    let tries = if arg("--background") { 40 } else { 1 };
    for i in 0..tries {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(500))
        }
        let item = Item {
            mail: mail.clone(),
            polish: settings.polish,
            level: 0,
            lines: Vec::new(),
        };
        if let Ok(handle) = item.spawn()
            && let Ok(mut own) = ITEM.lock()
        {
            *own = Some(handle);
            return true;
        }
    }
    false
}
pub fn stop() {
    if let Some(item) = ITEM.lock().ok().and_then(|mut i| i.take()) {
        item.shutdown().wait()
    }
}
fn change(new: impl FnOnce(&mut Item)) {
    if let Some(item) = ITEM.lock().ok().and_then(|i| i.clone()) {
        item.update(new);
    }
}
pub fn status(level: u8, lines: impl FnOnce() -> Vec<Line>) {
    static LAST: Mutex<(u8, Vec<Line>)> = Mutex::new((0, Vec::new()));
    let now = (level, lines());
    if let Ok(mut last) = LAST.lock()
        && *last != now
    {
        *last = now.clone();
        change(|i| (i.level, i.lines) = now)
    }
}
pub fn configure(settings: &storage::Settings) {
    let polish = settings.polish;
    change(|i| i.polish = polish)
}

/// A file that the desktop runs after sign-in.
pub fn autostart(on: bool) -> bool {
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let dir = dir
        .filter(|d| d.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")));
    let Some(dir) = dir.map(|d| d.join("autostart")) else {
        return false;
    };
    let file = dir.join("USBscape.desktop");
    if !on {
        return std::fs::remove_file(&file).is_ok() || !file.exists();
    }
    let Some(exe) = std::env::current_exe().ok() else {
        return false;
    };
    let Some(exe) = exe.to_str() else {
        return false;
    };
    std::fs::create_dir_all(&dir).is_ok() && std::fs::write(file, entry(exe)).is_ok()
}
fn entry(exe: &str) -> String {
    // Two layers: the quotes of `Exec`, then the escapes of the file itself.
    let mut quoted = String::new();
    for c in exe.chars() {
        match c {
            '\\' => quoted += "\\\\\\\\",
            '"' | '`' | '$' => {
                quoted += "\\\\";
                quoted.push(c)
            }
            '%' => quoted += "%%",
            c => quoted.push(c),
        }
    }
    let plain = exe.replace('\\', "\\\\");
    format!(
        "[Desktop Entry]\nType=Application\nName=USBscape\nIcon=usbscape\n\
         Exec=\"{quoted}\" --background\nTryExec={plain}\nTerminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// What the thread for the bus is asked to show.
struct Note {
    title: String,
    body: String,
    button: String,
    port: String,
    test: bool,
}
static NOTES: Mutex<Option<Sender<Note>>> = Mutex::new(None);
static ANSWERS: AtomicBool = AtomicBool::new(false);
/// Animations are off in the desktop.
static STILL: AtomicBool = AtomicBool::new(false);
static DARK: AtomicBool = AtomicBool::new(false);
const BUS: &str = "org.freedesktop.Notifications";

/// The desktop shows its own notifications, in its own look and only when the
/// person wants to be disturbed.
pub fn tell(t: &crate::Toast, button: &str) -> bool {
    let note = Note {
        title: t.title.clone(),
        body: t.body.clone(),
        button: button.into(),
        port: t.port.clone(),
        test: t.test,
    };
    let sent = NOTES
        .lock()
        .ok()
        .and_then(|n| Some(n.as_ref()?.send(note).is_ok()));
    // Without that service only X11 has a place for our own.
    ANSWERS.load(Relaxed) && sent == Some(true) || !panels()
}
pub fn accepts_toast() -> bool {
    true
}
/// The bus can be slow to answer, so it gets a thread.
fn speak(mail: Mail) {
    let (tx, notes) = mpsc::channel::<Note>();
    if let Ok(mut n) = NOTES.lock() {
        *n = Some(tx)
    }
    std::thread::spawn(move || {
        let bus = blocking::Connection::session().ok()?;
        look(&bus);
        mail.poke();
        let (own, listener) = (bus.clone(), mail.clone());
        std::thread::spawn(move || {
            let proxy = blocking::Proxy::new(&own, PORTAL, DESKTOP, SETTINGS).ok()?;
            for _ in proxy.receive_signal("SettingChanged").ok()? {
                look(&own);
                listener.poke()
            }
            Some(())
        });
        let path = "/org/freedesktop/Notifications";
        let can = bus.call_method(Some(BUS), path, Some(BUS), "GetCapabilities", &());
        let can = can.ok()?;
        let can: Vec<String> = can.body().deserialize().ok()?;
        let has = |s: &str| can.iter().any(|c| c == s);
        let (tags, buttons) = (has("body-markup"), has("actions"));
        // Xfce would draw a button for a click on the notification itself.
        let about = bus.call_method(Some(BUS), path, Some(BUS), "GetServerInformation", &());
        let about = about.ok().and_then(|m| {
            let (name, ..) = m
                .body()
                .deserialize::<(String, String, String, String)>()
                .ok()?;
            Some(name)
        });
        let xfce = about.is_some_and(|n| n.starts_with("Xfce"));
        ANSWERS.store(true, Relaxed);
        // The number of the latest one, and what it is about.
        static LAST: Mutex<Option<(u32, String, bool)>> = Mutex::new(None);
        if buttons {
            let bus = bus.clone();
            std::thread::spawn(move || {
                let proxy = blocking::Proxy::new(&bus, BUS, path, BUS).ok()?;
                for signal in proxy.receive_signal("ActionInvoked").ok()? {
                    let Ok((id, _)) = signal.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    let last = LAST.lock().ok().and_then(|l| l.clone());
                    if let Some((_, port, test)) = last.filter(|l| l.0 == id)
                        && !mail.send(Msg::Answer(port, test))
                    {
                        break;
                    }
                }
                Some(())
            });
        }
        for note in notes {
            let old = LAST.lock().ok().and_then(|l| Some(l.as_ref()?.0));
            let body = if tags { escape(&note.body) } else { note.body };
            let actions = match buttons {
                true if xfce => vec!["go", &note.button],
                true => vec!["default", &note.button, "go", &note.button],
                false => Vec::new(),
            };
            let hints: HashMap<&str, Value<'_>> = [
                ("desktop-entry", Value::from("USBscape")),
                ("category", Value::from("device.added")),
            ]
            .into();
            let args = (
                "USBscape",
                old.unwrap_or(0),
                "usbscape",
                note.title.as_str(),
                body.as_str(),
                actions,
                hints,
                9000_i32,
            );
            let sent = bus.call_method(Some(BUS), path, Some(BUS), "Notify", &args);
            let id = sent.ok().and_then(|m| m.body().deserialize::<u32>().ok());
            if let (Some(id), Ok(mut last)) = (id, LAST.lock()) {
                *last = Some((id, note.port, note.test))
            }
        }
        Some(())
    });
}
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
/// What the desktop says about colours and animations.
fn look(bus: &blocking::Connection) {
    let read = |group: &str, key: &str| {
        let body = (group, key);
        let answer = bus.call_method(Some(PORTAL), DESKTOP, Some(SETTINGS), "Read", &body);
        let answer = answer.ok()?;
        // Older portals wrap the value twice.
        let mut value: zbus::zvariant::OwnedValue = answer.body().deserialize().ok()?;
        while let Ok(inner) = value
            .downcast_ref::<Value<'_>>()
            .and_then(|v| v.try_to_owned())
        {
            value = inner
        }
        Some(value.to_string())
    };
    let scheme = read("org.freedesktop.appearance", "color-scheme");
    DARK.store(scheme.as_deref() == Some("1"), Relaxed);
    let moves = read("org.gnome.desktop.interface", "enable-animations");
    let pace = read("org.kde.kdeglobals.KDE", "AnimationDurationFactor");
    let pace = pace.and_then(|v| v.trim_matches('"').parse::<f32>().ok());
    STILL.store(
        moves.as_deref() == Some("false") || pace == Some(0.),
        Relaxed,
    )
}
/// The window library does not know the theme of the desktop.
pub fn dark() -> Option<bool> {
    Some(DARK.load(Relaxed))
}
/// Animations, transparency, and power for full effects.
pub fn effects() -> (bool, bool, bool) {
    let supplies = std::fs::read_dir("/sys/class/power_supply");
    let mut mains = supplies.into_iter().flatten().flatten().filter_map(|d| {
        let read = |f: &str| std::fs::read_to_string(d.path().join(f)).ok();
        (read("type")?.trim() == "Mains").then(|| read("online").is_some_and(|s| s.trim() == "1"))
    });
    // Without a known adapter this is a desktop computer.
    let first = mains.next();
    let power = first.is_none_or(|on| on || mains.any(|on| on));
    (!STILL.load(Relaxed), true, power)
}

pub fn double_click() -> Duration {
    Duration::from_millis(500)
}
/// Give back what the last window needed. The C library would keep it.
pub fn trim() {
    unsafe {
        libc::malloc_trim(0);
    }
}
/// The rest of the setup belongs to macOS.
pub fn settle(_: Option<Surface>) {}
pub fn close() {}
/// The panel, as X11 knows it.
static VIEW: AtomicU32 = AtomicU32::new(0);
/// Window managers may keep the focus from a window that opens on its own.
/// Here a click has asked for it.
pub fn seize() {
    let view = VIEW.load(Relaxed);
    if view != 0
        && let Ok((x, _)) = x11rb::connect(None)
        && let Ok(sent) = x.set_input_focus(InputFocus::PARENT, view, x11rb::CURRENT_TIME)
    {
        // Refused as long as the window is not on the screen.
        let _ = sent.check();
    }
}
/// A panel is not one more window in the list of open ones.
pub fn style(cc: &eframe::CreationContext<'_>, surface: Surface, _: bool) {
    let window = match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(w)) if surface != Surface::Window => w.window as u32,
        _ => 0,
    };
    VIEW.store(window, Relaxed);
    if window == 0 {
        return;
    }
    let done = || -> Option<()> {
        let (x, screen) = x11rb::connect(None).ok()?;
        let root = x.setup().roots[screen].root;
        let atom = |name: &str| {
            Some(
                x.intern_atom(false, name.as_bytes())
                    .ok()?
                    .reply()
                    .ok()?
                    .atom,
            )
        };
        let name = atom("_NET_WM_STATE")?;
        let states = [
            atom("_NET_WM_STATE_SKIP_TASKBAR")?,
            atom("_NET_WM_STATE_SKIP_PAGER")?,
            atom("_NET_WM_STATE_ABOVE")?,
        ];
        // The window manager reads this when it meets the window, and hears the
        // same as a wish in case they have already met.
        let _ = x.change_property32(PropMode::REPLACE, window, name, AtomEnum::ATOM, &states);
        for state in states {
            let wish = ClientMessageEvent::new(32, window, name, [1, state, 0, 1, 0]);
            let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
            let _ = x.send_event(false, root, to, wish);
        }
        x.sync().ok()
    };
    done();
}
pub fn popup(view: egui::ViewportBuilder, p: &Place) -> egui::ViewportBuilder {
    // The first number of the window is its corner in pixels.
    let scale = p.scale.max(0.1);
    let view = view.with_window_type(X11WindowType::Utility);
    match p.corner {
        Some(c) => view.with_position((c / scale).to_pos2()),
        None => view,
    }
}
pub fn place(surface: Surface) -> Place {
    let panel = surface == Surface::Panel;
    let size = if panel { crate::PANEL } else { crate::TOAST };
    let x = panels().then(|| x11rb::connect(None).ok()).flatten();
    let root = x.as_ref().map(|(x, n)| (x, x.setup().roots[*n].root));
    let pointer = root.and_then(|(x, root)| {
        let p = x.query_pointer(root).ok()?.reply().ok()?;
        Some((p.root_x.into(), p.root_y.into()))
    });
    let screens = screen::all();
    let holds = |s: &&screen::Screen, (x, y): (i32, i32)| {
        let own = |v, at: i32, size: i32| v >= at && v < at + size;
        own(x, s.at[0], s.size[0]) && own(y, s.at[1], s.size[1])
    };
    let under = pointer.filter(|_| panel);
    let main = under.and_then(|p| screens.iter().find(|s| holds(s, p)));
    let main = main.or(screens.first()).copied().unwrap_or(screen::Screen {
        at: [0; 2],
        size: [1280, 800],
        scale: 1.,
    });
    let whole = RECT {
        left: main.at[0],
        top: main.at[1],
        right: main.at[0] + main.size[0],
        bottom: main.at[1] + main.size[1],
    };
    let work = root.and_then(|(x, root)| work_area(x, root));
    let work = work.map_or(whole, |w| cut(w, whole));
    let work = if work.right - work.left > 400 {
        work
    } else {
        whole
    };
    // The click tells where the icon is. A notification goes where most
    // desktops have theirs.
    let half = (12. * main.scale) as i32;
    let (cx, cy) = under.unwrap_or((whole.right, whole.top));
    let icon = RECT {
        left: cx - half,
        top: cy - half,
        right: cx + half,
        bottom: cy + half,
    };
    let spot = layout(
        icon,
        whole,
        work,
        main.scale,
        size,
        panel && under.is_some(),
    );
    let behind = root.and_then(|(x, root)| picture(x, root, spot.window));
    spot.place(icon, behind)
}
/// The part of the screens that no bar covers.
fn work_area(x: &impl Connection, root: u32) -> Option<RECT> {
    let atom = x
        .intern_atom(true, b"_NET_WORKAREA")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let r = x.get_property(false, root, atom, AtomEnum::CARDINAL, 0, 4);
    let r = r.ok()?.reply().ok()?;
    let v: Vec<i32> = r.value32()?.map(|v| v as i32).collect();
    let [x, y, w, h] = v[..] else {
        return None;
    };
    Some(RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    })
}
/// The desktop under a window that is about to open, so that its glass has
/// something real to bend.
fn picture(x: &impl Connection, root: u32, r: RECT) -> Option<Shot> {
    let g = x.get_geometry(root).ok()?.reply().ok()?;
    let format = x
        .setup()
        .pixmap_formats
        .iter()
        .find(|f| f.depth == g.depth)?;
    let all = RECT {
        left: 0,
        top: 0,
        right: g.width.into(),
        bottom: g.height.into(),
    };
    // Parts beyond the edge of the screen cannot be read.
    if cut(r, all) != r || format.bits_per_pixel != 32 {
        return None;
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let ask = x.get_image(
        ImageFormat::Z_PIXMAP,
        root,
        r.left as _,
        r.top as _,
        w as _,
        h as _,
        !0,
    );
    let data = ask.ok()?.reply().ok()?.data;
    let little = x.setup().image_byte_order == x11rb::protocol::xproto::ImageOrder::LSB_FIRST;
    let pixels: Vec<_> = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| match little {
            true => Color32::from_rgb(p[2], p[1], p[0]),
            false => Color32::from_rgb(p[1], p[2], p[3]),
        })
        .collect();
    (pixels.len() == (w * h) as usize).then(|| Shot {
        origin: [r.left, r.top],
        image: egui::ColorImage::new([w as _, h as _], pixels),
    })
}
/// The first card is the one that draws the desktop. Asking for the fastest one
/// would wake the big one in a laptop, and every picture had to be copied over.
pub fn gpu(gpu: &mut Option<super::Gpu>) -> egui_wgpu::WgpuConfiguration {
    *gpu = Some(super::Gpu);
    let mut config = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(new) = &mut config.wgpu_setup {
        new.native_adapter_selector = Some(std::sync::Arc::new(|all, surface| {
            let fits = |a: &&wgpu::Adapter| surface.is_none_or(|s| a.is_surface_supported(s));
            let real = |a: &&wgpu::Adapter| a.get_info().device_type != wgpu::DeviceType::Cpu;
            let mut found = all.iter().filter(fits);
            let first = found.clone().find(real).or_else(|| found.next());
            first.cloned().ok_or("no graphics driver".into())
        }))
    }
    config
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_odd_letters_starts_at_sign_in() {
        let file = entry(r#"/opt/my $apps/50% "x"/usbscape"#);
        let line = file.lines().find(|l| l.starts_with("Exec=")).unwrap();
        assert_eq!(
            line,
            r#"Exec="/opt/my \\$apps/50%% \\"x\\"/usbscape" --background"#
        );
    }
    /// With a desktop and somebody who presses the button.
    #[test]
    #[ignore = "shows a notification"]
    fn a_notification_brings_an_answer() {
        let (mail, inbox) = Mail::new();
        speak(mail);
        std::thread::sleep(Duration::from_secs(1));
        let toast = crate::Toast {
            port: "a-1".into(),
            title: "Pendrive <64> & co. działa wolniej, niż potrafi".into(),
            body: "Łącze ma 480 Mb/s, a urządzenie potrafi 5 Gb/s & więcej.".into(),
            test: true,
        };
        assert!(tell(&toast, "Testuj prędkość"));
        let answer = inbox.recv_timeout(Duration::from_secs(8));
        assert!(matches!(answer, Ok(Msg::Answer(p, true)) if p == "a-1"));
    }
    #[test]
    fn names_of_devices_are_no_tags() {
        assert_eq!(escape("A&B <Pro>"), "A&amp;B &lt;Pro&gt;");
    }
}
