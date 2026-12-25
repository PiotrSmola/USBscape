//! Tests of what a person holds or wears: mouse, keyboard, microphone and
//! headphones. Nothing starts before someone opens them, nothing is saved.
use crate::{
    art, audio::*, bench::*, icons::*, input::*, theme::*, widgets::*, window::TOP, words::Tip, *,
};
use egui::*;
use usb_core::{Device, Kind, Port, Speed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Test {
    #[default]
    Mouse,
    Keys,
    Mic,
    Sound,
}
impl Test {
    const ALL: [Self; 4] = [Self::Mouse, Self::Keys, Self::Mic, Self::Sound];
    pub fn of(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Mouse => Some(Self::Mouse),
            Kind::Keyboard => Some(Self::Keys),
            Kind::Microphone => Some(Self::Mic),
            Kind::Audio | Kind::Speaker | Kind::SoundCard => Some(Self::Sound),
            _ => None,
        }
    }
    fn kind(self) -> Kind {
        match self {
            Self::Mouse => Kind::Mouse,
            Self::Keys => Kind::Keyboard,
            Self::Mic => Kind::Microphone,
            Self::Sound => Kind::Audio,
        }
    }
    fn name(self, l: Lang) -> [&'static str; 2] {
        match self {
            Self::Mouse => [
                l.t("Mouse", "Mysz"),
                l.t("report rate, double click", "raporty, dwuklik, refleks"),
            ],
            Self::Keys => [
                l.t("Keyboard", "Klawiatura"),
                l.t(
                    "ghosting, every key, reaction",
                    "ghosting, klawisze, refleks",
                ),
            ],
            Self::Mic => [
                l.t("Microphone", "Mikrofon"),
                l.t("test recording and noise", "nagranie próbne i szum"),
            ],
            Self::Sound => [
                l.t("Sound", "Dźwięk"),
                l.t(
                    "headphones, speakers, 20 Hz to 20 kHz",
                    "słuchawki, głośniki, 20 Hz do 20 kHz",
                ),
            ],
        }
    }
    fn sounds(self) -> bool {
        matches!(self, Self::Mic | Self::Sound)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Main,
    Clicks,
    React,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    Left,
    #[default]
    Both,
    Right,
}
/// Any device, instead of one port or endpoint.
const ALL: &str = "*";

pub struct State {
    pub test: Test,
    pub view: View,
    /// A port or a sound endpoint for each test. Empty until something is known.
    chosen: [String; 4],
    /// A USB device whose endpoint should be chosen once the system lists them.
    wish: Option<String>,
    pub input: Input,
    ears: Option<(Receiver<Tap>, Option<platform::Listener>)>,
    pub sound: Option<Sound>,
    pub react: React,
    /// Where clicks count.
    pad: Option<Rect>,
    /// Without a listener: when the window passed its last events, and where
    /// the pointer was.
    fed: Instant,
    pointer: Option<Pos2>,
    exact: bool,
    modifiers: Modifiers,
    volume: u8,
    pub hertz: f32,
    side: Side,
    sweep: bool,
    /// The highest tone someone heard in a sweep.
    pub heard: Option<f32>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            test: Test::default(),
            view: View::default(),
            chosen: Default::default(),
            wish: None,
            input: Input::default(),
            ears: None,
            sound: None,
            react: React::default(),
            pad: None,
            fed: Instant::now(),
            pointer: None,
            exact: false,
            modifiers: Modifiers::NONE,
            volume: 40,
            hertz: 1000.,
            side: Side::Both,
            sweep: false,
            heard: None,
        }
    }
}
impl State {
    fn again(&mut self) {
        let only = self.input.only;
        self.input = Input {
            only,
            ..Default::default()
        };
        self.react = React::default();
        self.heard = None;
    }
    /// Nothing listens to the devices, so the events of the window are the test.
    fn deaf(&self) -> bool {
        self.ears.as_ref().is_some_and(|e| e.1.is_none())
    }
    /// Whether every move of the mouse is needed.
    pub fn feels(&self) -> bool {
        self.test == Test::Mouse && self.deaf()
    }
    /// Let go of the devices.
    pub fn close(&mut self) {
        if self.ears.is_some() || self.sound.is_some() {
            self.ears = None;
            self.sound = None;
            self.sweep = false;
            self.again()
        }
    }
}

/// A key on the drawn keyboard: place and size in key widths, scan code, label
/// and the name that windows without a listener know it by.
pub struct Cap {
    area: Rect,
    pub code: u16,
    label: &'static str,
    key: Option<Key>,
}
const GAP: f32 = 0.35;
/// A full keyboard, 22.7 by 6.35 keys.
#[rustfmt::skip]
pub fn caps() -> &'static [Cap] {
    static CAPS: std::sync::OnceLock<Vec<Cap>> = std::sync::OnceLock::new();
    CAPS.get_or_init(|| {
        let mut out = Vec::new();
        let mut row = |x: f32, y: f32, keys: &[(u16, &'static str, f32, Option<Key>)]| {
            let mut x = x;
            for &(code, label, w, key) in keys {
                if code != 0 {
                    let area = rect(x, y, w, 1.);
                    out.push(Cap {
                        area,
                        code,
                        label,
                        key,
                    })
                }
                x += w
            }
        };
        use Key::*;
        let k = |code, label, key| (code, label, 1., Some(key));
        let wide = |code, label, w, key| (code, label, w, key);
        let hole = |w| (0, "", w, None);
        row(0., 0., &[
            k(1, "Esc", Escape), hole(1.), k(0x3b, "F1", F1), k(0x3c, "F2", F2), k(0x3d, "F3", F3),
            k(0x3e, "F4", F4), hole(0.5), k(0x3f, "F5", F5), k(0x40, "F6", F6), k(0x41, "F7", F7),
            k(0x42, "F8", F8), hole(0.5), k(0x43, "F9", F9), k(0x44, "F10", F10), k(0x57, "F11", F11),
            k(0x58, "F12", F12), hole(GAP), wide(0xe037, "PrtSc", 1., None),
            wide(0x46, "ScrLk", 1., None), wide(0xe11d, "Pause", 1., None),
        ]);
        let y = 1. + GAP;
        let (nav, pad) = (15. + GAP, 18. + GAP * 2.);
        row(0., y, &[
            k(0x29, "`", Backtick), k(2, "1", Num1), k(3, "2", Num2), k(4, "3", Num3), k(5, "4", Num4),
            k(6, "5", Num5), k(7, "6", Num6), k(8, "7", Num7), k(9, "8", Num8), k(0xa, "9", Num9),
            k(0xb, "0", Num0), k(0xc, "-", Minus), k(0xd, "=", Equals), wide(0xe, "Bksp", 2., Some(Backspace)),
        ]);
        row(0., y + 1., &[
            wide(0xf, "Tab", 1.5, Some(Tab)), k(0x10, "Q", Q), k(0x11, "W", W), k(0x12, "E", E), k(0x13, "R", R),
            k(0x14, "T", T), k(0x15, "Y", Y), k(0x16, "U", U), k(0x17, "I", I), k(0x18, "O", O),
            k(0x19, "P", P), k(0x1a, "[", OpenBracket), k(0x1b, "]", CloseBracket),
            wide(0x2b, "\\", 1.5, Some(Backslash)),
        ]);
        row(0., y + 2., &[
            wide(0x3a, "Caps", 1.75, None), k(0x1e, "A", A), k(0x1f, "S", S), k(0x20, "D", D), k(0x21, "F", F),
            k(0x22, "G", G), k(0x23, "H", H), k(0x24, "J", J), k(0x25, "K", K), k(0x26, "L", L),
            k(0x27, ";", Semicolon), k(0x28, "'", Quote), wide(0x1c, "Enter", 2.25, Some(Enter)),
        ]);
        row(0., y + 3., &[
            wide(0x2a, "Shift", 2.25, None), k(0x2c, "Z", Z), k(0x2d, "X", X), k(0x2e, "C", C), k(0x2f, "V", V),
            k(0x30, "B", B), k(0x31, "N", N), k(0x32, "M", M), k(0x33, ",", Comma), k(0x34, ".", Period),
            k(0x35, "/", Slash), wide(0x36, "Shift", 2.75, None),
        ]);
        row(0., y + 4., &[
            wide(0x1d, "Ctrl", 1.25, None), wide(0xe05b, "Win", 1.25, None), wide(0x38, "Alt", 1.25, None),
            wide(0x39, "", 6.25, Some(Space)), wide(0xe038, "Alt", 1.25, None), wide(0xe05c, "Win", 1.25, None),
            wide(0xe05d, "Menu", 1.25, None), wide(0xe01d, "Ctrl", 1.25, None),
        ]);
        row(nav, y, &[k(0xe052, "Ins", Insert), k(0xe047, "Home", Home), k(0xe049, "PgUp", PageUp)]);
        row(nav, y + 1., &[k(0xe053, "Del", Delete), k(0xe04f, "End", End), k(0xe051, "PgDn", PageDown)]);
        row(nav + 1., y + 3., &[k(0xe048, "↑", ArrowUp)]);
        row(nav, y + 4., &[k(0xe04b, "←", ArrowLeft), k(0xe050, "↓", ArrowDown), k(0xe04d, "→", ArrowRight)]);
        let n = |code, label| (code, label, 1., None);
        row(pad, y, &[n(0x45, "Num"), n(0xe035, "/"), n(0x37, "*"), n(0x4a, "-")]);
        row(pad, y + 1., &[n(0x47, "7"), n(0x48, "8"), n(0x49, "9"), n(0x4e, "+")]);
        row(pad, y + 2., &[n(0x4b, "4"), n(0x4c, "5"), n(0x4d, "6")]);
        row(pad, y + 3., &[n(0x4f, "1"), n(0x50, "2"), n(0x51, "3"), n(0xe01c, "Ent")]);
        row(pad, y + 4., &[wide(0x52, "0", 2., None), n(0x53, ".")]);
        for c in &mut out {
            if matches!(c.code, 0x4e | 0xe01c) {
                c.area.max.y += 1.
            }
        }
        out
    })
}
fn label(code: u16) -> String {
    let cap = caps().iter().find(|c| c.code == code);
    match cap.map(|c| c.label) {
        Some("") => "Space".into(),
        Some(s) => s.into(),
        None => format!("0x{code:02X}"),
    }
}
/// Whether a sound endpoint belongs to a USB device. Windows calls it
/// "Microphone (name of the product)".
fn belongs(end: &End, d: &Device) -> bool {
    let has = |s: &str| s.len() > 3 && end.name.to_lowercase().contains(&s.to_lowercase());
    let inner = d.id.interfaces.iter().filter_map(|i| i.split_once(" · "));
    let mut sound =
        inner.filter(|(class, _)| ["media", "audioendpoint"].contains(&&*class.to_lowercase()));
    sound.any(|(_, name)| has(name)) || has(&d.id.name)
}
/// One value with its name below.
fn fact(p: &Painter, at: Pos2, value: &str, name: &str, c: Color32, pal: Palette) {
    text(p, at + vec2(0., 13.), value, 25., true, c);
    text(p, at + vec2(0., 37.), name, 12., false, pal.sub);
}
pub fn facts(p: &Painter, r: Rect, y: f32, all: &[(String, &str, Color32)], pal: Palette) -> f32 {
    let w = r.width() / all.len().max(1) as f32;
    for (i, (value, name, c)) in all.iter().enumerate() {
        fact(p, pos2(r.left() + w * i as f32, y), value, name, *c, pal)
    }
    y + 64.
}
fn millis(d: Duration) -> String {
    format!("{} ms", d.as_millis())
}
pub fn say(word: &str, why: impl Into<String>) -> Verdict {
    Verdict {
        word: word.into(),
        line: String::new(),
        why: why.into(),
        alone: false,
    }
}
/// A frequency the way people write it.
fn hertz(l: Lang, h: f32) -> String {
    if h < 999.5 {
        format!("{h:.0} Hz")
    } else {
        format!("{} kHz", l.rate(f64::from((h / 100.).round() / 10.)))
    }
}

impl App {
    /// Whether a test of a peripheral is on show.
    pub fn testing(&self) -> bool {
        self.surface == Some(Surface::Window)
            && self.page == Page::Bench
            && self.bench.mode == Mode::Gear
            && !self.quit
    }
    /// From the button next to a device.
    pub fn open_gear(&mut self, port: &str) {
        let device = self.snap.find(port).and_then(|p| p.device.as_ref());
        let Some(test) = device.and_then(|d| Test::of(d.kind())) else {
            return;
        };
        if self.bench.active.is_some() {
            let s = "A drive is being tested. Wait or stop that test first.";
            let pl = "Trwa test nośnika. Poczekaj albo najpierw go przerwij.";
            return self.say(self.lang.t(s, pl));
        }
        self.bench.mode = Mode::Gear;
        self.gear_test(test);
        self.gear.view = View::Main;
        if test.sounds() {
            self.gear.wish = Some(port.into())
        } else {
            self.gear.chosen[test as usize] = port.into()
        }
        self.gear.again();
        self.open_window(Page::Bench)
    }
    fn gear_test(&mut self, test: Test) {
        let g = &mut self.gear;
        if g.test != test {
            g.close();
            g.again();
            g.test = test;
            g.view = View::Main;
        }
    }
    fn gear_ports(&self, test: Test) -> Vec<(String, String, (u16, u16))> {
        let ports = self.snap.ports();
        let of = |p: &&Port| {
            let d = p.device.as_ref()?;
            let ok = Test::of(d.kind()) == Some(test) && !d.failed();
            ok.then(|| (p.key.clone(), d.id.name.clone(), (d.vid, d.pid)))
        };
        ports.iter().filter_map(of).collect()
    }
    /// Listen while a test is on show, and only then.
    pub fn gear_tick(&mut self, ctx: &Context) {
        if !self.testing() {
            return self.gear.close();
        }
        let test = self.gear.test;
        if test.sounds() {
            self.gear.ears = None;
            let mail = &self.mail;
            self.gear
                .sound
                .get_or_insert_with(|| Sound::start(mail.clone()));
            self.gear_ends();
            return;
        }
        self.gear.sound = None;
        // The port may be empty by now, then any device does.
        let ports = self.gear_ports(test);
        let chosen = &mut self.gear.chosen[test as usize];
        if chosen != ALL && !ports.iter().any(|p| p.0 == *chosen) {
            *chosen = match &ports[..] {
                [one] => one.0.clone(),
                _ => ALL.into(),
            }
        }
        let only = ports.iter().find(|p| p.0 == *chosen).map(|p| p.2);
        // The window itself does not know which device its events come from.
        let mail = &self.mail;
        let ears = self.gear.ears.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let own = (!cfg!(test)).then(|| platform::Listener::start(tx, mail.clone()));
            (rx, own.flatten())
        });
        let only = only.filter(|_| ears.1.is_some() && !self.replay);
        let taps: Vec<_> = ears.0.try_iter().collect();
        if self.gear.input.only != only {
            self.gear.input.only = only;
            self.gear.again()
        }
        if let Some(port) = ports
            .iter()
            .find(|p| p.0 == self.gear.chosen[test as usize])
        {
            self.ask_details(&port.0)
        }
        self.gear_take(ctx, taps)
    }
    fn gear_take(&mut self, ctx: &Context, taps: Vec<Tap>) {
        let limit = platform::double_click();
        let spot = ctx.input(|i| i.pointer.latest_pos());
        let g = &mut self.gear;
        let inside = g.pad.is_some_and(|r| spot.is_some_and(|m| r.contains(m)));
        for tap in taps {
            let before = (g.input.key, g.input.button);
            g.input.take(tap, limit, inside);
            let now = (g.input.key, g.input.button);
            if g.view == View::React && now != before {
                // Anything that nobody can foresee is good enough here.
                let chance = tap.at.duration_since(self.opened).subsec_nanos() / 977;
                g.react.press(tap.at, chance as u8)
            }
        }
    }
    /// Before the window sees its events: keys under test must not press
    /// buttons here, and without a listener the events themselves are the data.
    pub fn gear_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        let g = &self.gear;
        let on = self.testing() && !g.test.sounds() && !self.greeting() && !self.guided();
        let writing = ctx.memory(|m| m.focused()) == Some(Id::new("search"));
        if !on || writing || !raw.focused {
            self.gear.pointer = None;
            return;
        }
        if g.deaf() {
            self.gear_feed(ctx, raw)
        }
        let held = self.gear.input.keys.escape;
        if self.gear.test == Test::Keys {
            // Someone without a mouse has to get out as well.
            if held.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) {
                self.bench.mode = Mode::Drive;
                return;
            }
            if held.is_some() {
                ctx.request_repaint()
            }
            raw.events
                .retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)))
        }
    }
    fn gear_feed(&mut self, ctx: &Context, raw: &RawInput) {
        let g = &mut self.gear;
        let now = Instant::now();
        let mut all = Vec::new();
        g.exact |= raw.events.iter().any(|e| matches!(e, Event::MouseMoved(_)));
        for e in &raw.events {
            all.extend(match e {
                Event::MouseMoved(by) => Some(What::Move([by.x, by.y])),
                Event::PointerMoved(m) => {
                    let by = *m - g.pointer.unwrap_or(*m);
                    g.pointer = Some(*m);
                    (!g.exact).then_some(What::Move([by.x, by.y]))
                }
                Event::PointerButton {
                    button, pressed, ..
                } => {
                    let i = match button {
                        PointerButton::Primary => 0,
                        PointerButton::Secondary => 1,
                        PointerButton::Middle => 2,
                        PointerButton::Extra1 => 3,
                        PointerButton::Extra2 => 4,
                    };
                    Some(What::Button(i, *pressed))
                }
                Event::MouseWheel { delta, .. } if delta.y != 0. => Some(What::Wheel(delta.y > 0.)),
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    ..
                } => {
                    let key = physical_key.unwrap_or(*key);
                    let cap = caps().iter().find(|c| c.key == Some(key));
                    cap.map(|c| What::Key(c.code, *pressed))
                }
                _ => None,
            })
        }
        let (old, new) = (g.modifiers, raw.modifiers);
        for (a, b, code) in [
            (old.shift, new.shift, 0x2a),
            (old.ctrl, new.ctrl, 0x1d),
            (old.alt, new.alt, 0x38),
        ] {
            if a != b {
                all.push(What::Key(code, b))
            }
        }
        g.modifiers = new;
        // Events of one picture came one after another since the last one.
        let span = now.duration_since(g.fed).min(Duration::from_millis(30));
        let n = all.len() as u32;
        let from = now - span;
        g.fed = now;
        let at = |i: usize| from + span * (i as u32 + 1) / n;
        let taps = all.into_iter().enumerate().map(|(i, what)| Tap {
            at: at(i),
            from: None,
            what,
        });
        let taps = taps.collect();
        self.gear_take(ctx, taps)
    }
    /// Choose an endpoint once the system has listed them.
    fn gear_ends(&mut self) {
        let snap = self.snap.clone();
        let g = &mut self.gear;
        let Some(sound) = &g.sound else { return };
        let board = sound.board();
        let Some(ends) = &board.ends else { return };
        let records = g.test == Test::Mic;
        let mut all = ends.iter().filter(|e| e.records == records);
        let chosen = &mut g.chosen[g.test as usize];
        let wish = g.wish.take();
        let device = wish.and_then(|k| snap.find(&k)?.device.as_ref());
        if let Some(e) = device.and_then(|d| all.clone().find(|e| belongs(e, d))) {
            *chosen = e.id.clone()
        } else if !all.clone().any(|e| e.id == *chosen) {
            let first = all.clone().find(|e| e.first).or_else(|| all.next());
            *chosen = first.map(|e| e.id.clone()).unwrap_or_default()
        }
    }

    pub fn gear_options(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let start = r.bottom() - 48.;
        scroll(ui, "options", r.with_max_y(start - 14.), |ui, r| {
            let p = ui.painter().clone();
            self.modes(ui, pos2(r.left(), r.top() + 15.));
            let mut y = r.top() + 45.;
            for test in Test::ALL {
                let area = rect(r.left(), y, r.width(), 54.);
                let words = area.with_min_x(area.left() + 54.);
                let on = self.gear.test == test;
                let id = ("gear", test as usize);
                if choice(ui, id, area, words, on, test.name(l), pal.sub, pal) {
                    self.gear_test(test)
                }
                art::kind(&p, test.kind(), area.left_center() + vec2(34., 0.), 50.);
                y += 56.;
            }
            y += 22.;
            let title = l.t("Which one", "Które urządzenie");
            text(&p, pos2(r.left() + 14., y), title, 12., true, pal.sub);
            y += 16.;
            let test = self.gear.test;
            let mut rows: Vec<(String, String, String)> = Vec::new();
            if test.sounds() {
                let board = self.gear.sound.as_ref().map(|s| s.board());
                let ends = board.as_ref().and_then(|b| b.ends.as_ref());
                let records = test == Test::Mic;
                for e in ends.into_iter().flatten().filter(|e| e.records == records) {
                    let first = l.t("default, ", "domyślne, ");
                    let note = format!(
                        "{}{} kHz, {}",
                        if e.first { first } else { "" },
                        l.rate(f64::from(e.rate) / 1000.),
                        l.plural(
                            usize::from(e.channels),
                            ["channel", "channels"],
                            ["kanał", "kanały", "kanałów"]
                        )
                    );
                    rows.push((e.id.clone(), e.name.clone(), note))
                }
                if rows.is_empty() {
                    let s = match (ends, records) {
                        (None, _) => l.t("Looking for sound devices…", "Szukam urządzeń dźwięku…"),
                        (_, true) => l.t(
                            "The system lists no microphone.",
                            "System nie widzi żadnego mikrofonu.",
                        ),
                        _ => l.t(
                            "The system lists no headphones or speakers.",
                            "System nie widzi żadnych słuchawek ani głośników.",
                        ),
                    };
                    let at = pos2(r.left() + 14., y + 4.);
                    y += para(&p, at, s, 13., false, r.width() - 20., pal.sub) + 10.;
                }
            } else {
                for (key, name, _) in self.gear_ports(test) {
                    let place = self.snap.find(&key).map(|p| self.port_name(p));
                    let place = place.unwrap_or_default();
                    rows.push((key, name, place))
                }
                let (name, note) = if test == Test::Mouse {
                    (
                        l.t("Any mouse", "Dowolna mysz"),
                        l.t("also Bluetooth and a touchpad", "także Bluetooth i gładzik"),
                    )
                } else {
                    (
                        l.t("Any keyboard", "Dowolna klawiatura"),
                        l.t("also Bluetooth and a laptop", "także Bluetooth i laptop"),
                    )
                };
                rows.push((ALL.into(), name.into(), note.into()))
            }
            for (key, name, note) in rows {
                let area = rect(r.left(), y, r.width(), 50.);
                let on = self.gear.chosen[test as usize] == key;
                let id = ("which", &key);
                if choice(ui, id, area, area, on, [&name, &note], pal.sub, pal) && !on {
                    self.gear.chosen[test as usize] = key;
                    self.gear.again();
                    if let Some(s) = &self.gear.sound {
                        s.quiet();
                        self.gear.sweep = false;
                    }
                }
                y += 52.;
            }
            y + 10. - r.top()
        });
        self.gear_button(ui, rect(r.left(), start, r.width(), 48.));
    }
    fn gear_button(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let test = self.gear.test;
        let chosen = self.gear.chosen[test as usize].clone();
        let g = &mut self.gear;
        let Some(sound) = g.sound.as_ref().filter(|_| test.sounds()) else {
            let name = l.t("Start over", "Zacznij od nowa");
            let used = g.input.pace.total > 0
                || !g.input.keys.seen.is_empty()
                || !g.react.times.is_empty();
            if !(used || g.input.button.is_some()) {
                disabled(ui, r, name, pal)
            } else if primary(ui, "gear-again", r, name, pal) {
                g.again()
            }
            return;
        };
        let doing = sound.board().doing;
        if chosen.is_empty() {
            disabled(ui, r, l.t("No device", "Brak urządzenia"), pal);
            return;
        }
        let name = match (test, doing) {
            (Test::Mic, Doing::Recording) => l.t("Stop recording", "Zakończ nagranie"),
            (Test::Mic, _) => l.t("Record", "Nagraj"),
            (_, Doing::Tone) if g.sweep => l.t("I hear nothing now", "Już nie słyszę"),
            (_, Doing::Tone) => l.t("Stop the sound", "Wyłącz dźwięk"),
            _ => l.t("Play the sound", "Włącz dźwięk"),
        };
        if !primary(ui, "gear-sound", r, name, pal) {
            return;
        }
        match (test, doing) {
            (_, Doing::Tone) => {
                if g.sweep {
                    g.heard = Some(sound.knobs.now()).filter(|h| *h > 0.)
                }
                sound.quiet()
            }
            (_, Doing::Recording) => sound.quiet(),
            (Test::Mic, _) => sound.record(&chosen),
            _ => {
                g.sweep = false;
                sound.tone(&chosen)
            }
        }
        // The sweep ends with its sound.
        g.sweep = false;
    }

    pub fn gear_view(&mut self, ui: &mut Ui, r: Rect) {
        self.gear.pad = None;
        let tall = r.height();
        scroll(ui, "gear", r, |ui, r| {
            let mut y = r.top() + TOP + 8.;
            let l = self.lang;
            let views: &[_] = match self.gear.test {
                Test::Mouse => &[
                    (View::Main, l.t("Report rate", "Raporty")),
                    (View::Clicks, l.t("Clicks", "Kliknięcia")),
                    (View::React, l.t("Reaction", "Refleks")),
                ],
                Test::Keys => &[
                    (View::Main, l.t("Keys", "Klawisze")),
                    (View::React, l.t("Reaction", "Refleks")),
                ],
                _ => &[],
            };
            if !views.is_empty() {
                let before = self.gear.view;
                let at = pos2(r.left(), y + 11.);
                words(ui, "gear-view", at, &mut self.gear.view, views, self.pal);
                if before != self.gear.view {
                    self.gear.react = React::default()
                }
                y += 48.;
            }
            let area = Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), r.top() + tall - 30.));
            let end = match (self.gear.test, self.gear.view) {
                (Test::Mouse | Test::Keys, View::React) => self.reaction(ui, area),
                (Test::Mouse, View::Clicks) => self.clicks(ui, area),
                (Test::Mouse, _) => self.reports(ui, area),
                (Test::Keys, _) => self.keyboard(ui, area),
                (Test::Mic, _) => self.microphone(ui, area),
                (Test::Sound, _) => self.tones(ui, area),
            };
            end + 20. - r.top()
        });
    }
    /// The port under test, unless any device counts.
    fn gear_port(&self) -> Option<(&Port, &Device)> {
        let p = self.snap.find(&self.gear.chosen[self.gear.test as usize])?;
        Some((p, p.device.as_ref()?))
    }
    /// What the chosen device asks for in its USB description.
    fn gear_declared(&self, protocol: u8) -> Option<u32> {
        let (p, d) = self.gear_port()?;
        self.details.get(&p.key)?.reports(protocol, d.speed)
    }
    fn gear_others(&self) -> Option<Tip> {
        let l = self.lang;
        let i = &self.gear.input;
        let none = i.pace.total == 0 && i.keys.seen.is_empty() && i.button.is_none();
        (none && i.others > 20).then(|| Tip {
            title: l.t("That was another device.", "To było inne urządzenie.").into(),
            body: l
                .t(
                    "The events come from something else than the device chosen on the left. Choose it there or take any device.",
                    "Sygnały idą z innego urządzenia niż wybrane po lewej. Wybierz je tam albo weź dowolne.",
                )
                .into(),
        })
    }
    fn reports(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let pace = &self.gear.input.pace;
        let declared = self.gear_declared(2);
        let full = self
            .gear_port()
            .is_some_and(|(_, d)| d.speed == Speed::Full);
        let top = pace.top();
        let v = if let Some(tip) = self.gear_others() {
            say(&tip.title, tip.body)
        } else if let Some(top) = top {
            let common = usual(top);
            let n = common.unwrap_or((top / 10.).round() as u32 * 10);
            let every = l.rate(1000. / f64::from(n.max(1)));
            let word = match (l.0, common.is_some()) {
                (true, true) => format!("Mysz wysyła {n} raportów na sekundę."),
                (true, false) => format!("Mysz wysyła około {n} raportów na sekundę."),
                (false, true) => format!("The mouse sends {n} reports a second."),
                (false, false) => format!("The mouse sends about {n} reports a second."),
            };
            let mut why = match declared {
                Some(d) if (n as f32) < d as f32 * 0.8 => match l.0 {
                    true => format!(
                        "W swoim opisie USB ma {d}. Porusz nią szybciej. Jeśli to nie pomoże, sprawdź ustawienie w programie producenta i przełóż mysz z huba prosto do komputera."
                    ),
                    false => format!(
                        "Its USB description says {d}. Move it faster. If that does not help, check the setting in the maker's program and move the mouse from a hub to the computer itself."
                    ),
                },
                Some(_) if full && n >= 1000 => match l.0 {
                    true => format!(
                        "To jeden raport co {every} ms i najwięcej, na co pozwala łącze 12 Mb/s."
                    ),
                    false => format!(
                        "That is one report every {every} ms and the most that a 12 Mb/s link allows."
                    ),
                },
                _ => match l.0 {
                    true => format!(
                        "To jeden raport co {every} ms. Do pracy wystarcza 125, w grach przyjęło się 1000 i więcej."
                    ),
                    false => format!(
                        "That is one report every {every} ms. 125 is enough for work, games usually expect 1000 or more."
                    ),
                },
            };
            // The pictures in the tests show the Windows text.
            if cfg!(all(unix, not(test))) {
                why += l.t(
                    " This system passes movements on in batches, so the real rate can be higher.",
                    " Ten system przekazuje ruchy porcjami, więc prawdziwa wartość może być wyższa.",
                )
            }
            say(&word, why)
        } else {
            say(
                l.t("Draw quick circles.", "Rób myszą szybkie kółka."),
                l.t(
                    "A mouse reports only while it moves, so keep it going for a few seconds. The program counts every report, no matter how fast your screen is.",
                    "Mysz wysyła raporty tylko w ruchu, więc nie zatrzymuj jej przez kilka sekund. Program liczy każdy raport, niezależnie od szybkości ekranu.",
                ),
            )
        };
        let mut y = headline(&p, r, r.top(), &v, pal) + 26.;
        // The number of the moment, with the trace of the hand beside it.
        let live = pace.live(Instant::now());
        if live.is_some() {
            // Back to zero when the hand stops, although no report says so.
            ui.ctx().request_repaint_after(Duration::from_millis(300))
        }
        let n = live.map_or("0".into(), |v| format!("{v:.0}"));
        let c = if live.is_some() { pal.ink } else { pal.faint };
        let w = text(&p, pos2(r.left(), y + 34.), &n, 58., true, c);
        text(
            &p,
            pos2(r.left() + w + 12., y + 48.),
            "Hz",
            15.,
            true,
            pal.sub,
        );
        let now = l.t("reports right now", "raportów w tej chwili");
        text(&p, pos2(r.left(), y + 82.), now, 13., false, pal.sub);
        let pad = Rect::from_min_max(
            pos2(r.left() + r.width() * 0.45, y),
            pos2(r.right(), y + 96.),
        );
        self.trail(&p, pad);
        y += 124.;
        // Lines at a usual rate and half of it, with some room above.
        let high = pace.rates.iter().copied().fold(0., f32::max);
        let high = high.max(declared.unwrap_or(0) as f32);
        let line = RATES.into_iter().find(|v| *v as f32 >= high * 0.95);
        let line = line.map_or(high, |v| v as f32);
        let most = line * 1.1;
        let area = rect(
            r.left() + 44.,
            y,
            r.width() - 44.,
            (r.bottom() - y - 116.).clamp(120., 260.),
        );
        for v in [0., line * 0.5, line] {
            let at = area.bottom() - area.height() * v / most;
            p.hline(area.x_range(), at, Stroke::new(1.0_f32, pal.line));
            right(
                &p,
                pos2(area.left() - 10., at),
                &format!("{v:.0}"),
                11.5,
                false,
                pal.sub,
            );
        }
        let step = 6.;
        let fit = (area.width() / step) as usize;
        for (i, v) in pace.rates.iter().rev().take(fit).enumerate() {
            let x = area.right() - step * i as f32 - 4.;
            let bar = Rect::from_min_max(
                pos2(x, area.bottom() - area.height() * v / most),
                pos2(x + 4., area.bottom()),
            );
            let near = top.is_none_or(|t| *v >= t * 0.9);
            let c = if near {
                pal.speed(Speed::High)
            } else {
                pal.faint.gamma_multiply(0.6)
            };
            p.rect_filled(bar, 2, c);
        }
        if let Some(d) = declared {
            let at = area.bottom() - area.height() * d as f32 / most;
            let ends = [pos2(area.left(), at), pos2(area.right(), at)];
            p.extend(Shape::dashed_line(
                &ends,
                Stroke::new(1.2_f32, pal.sub),
                5.,
                5.,
            ));
            let s = format!("{} {d} Hz", l.t("its description says", "w opisie ma"));
            right(
                &p,
                pos2(area.right() - 2., at - 10.),
                &s,
                12.,
                false,
                pal.sub,
            );
        }
        y = area.bottom() + 26.;
        let some = |v: Option<String>| v.unwrap_or("–".into());
        let all = [
            (
                some(top.map(|v| format!("{v:.0} Hz"))),
                l.t("fast movement", "w szybkim ruchu"),
                pal.ink,
            ),
            (
                some(top.map(|_| format!("{:.0} Hz", pace.average()))),
                l.t("average", "średnio"),
                pal.ink,
            ),
            (
                some(top.map(|_| format!("{:.0}%", pace.steady() * 100.))),
                l.t("near the top", "blisko maksimum"),
                pal.ink,
            ),
            (
                some(top.map(|_| format!("{} ms", l.rate(pace.gap.as_secs_f64() * 1000.)))),
                l.t("longest pause", "najdłuższa przerwa"),
                pal.ink,
            ),
        ];
        facts(&p, r, y, &all, pal)
    }
    /// Every report as a dot. The faster the mouse reports, the denser the line.
    fn trail(&self, p: &Painter, r: Rect) {
        let pal = self.pal;
        p.rect_filled(r, 12, pal.hover);
        let trail = &self.gear.input.pace.trail;
        let mut at = Pos2::ZERO;
        let dots: Vec<Pos2> = trail
            .iter()
            .map(|by| {
                at += vec2(by[0], by[1]);
                at
            })
            .collect();
        let Some(first) = dots.first() else { return };
        let all = dots
            .iter()
            .fold(Rect::from_min_max(*first, *first), |a, d| {
                a.union(Rect::from_min_max(*d, *d))
            });
        let room = r.shrink(16.);
        let k = (room.width() / all.width().max(1.))
            .min(room.height() / all.height().max(1.))
            .min(3.);
        for (i, d) in dots.iter().enumerate() {
            let c = pal
                .brand
                .gamma_multiply(0.15 + 0.85 * i as f32 / dots.len() as f32);
            p.circle_filled(room.center() + (*d - all.center()) * k, 2.2, c);
        }
    }
    fn clicks(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let limit = platform::double_click();
        let names = [
            l.t("Left", "Lewy"),
            l.t("Right", "Prawy"),
            l.t("Middle", "Środkowy"),
            l.t("Back", "Wstecz"),
            l.t("Forward", "Dalej"),
        ];
        let c = &self.gear.input.clicks;
        let bad = c.buttons.iter().position(|b| b.echoes > 0);
        let fast = c.buttons.iter().filter_map(|b| b.fastest).min();
        let used: u32 = c.buttons.iter().map(|b| b.clicks).sum();
        let v = if let Some(tip) = self.gear_others() {
            say(&tip.title, tip.body)
        } else if let Some(i) = bad {
            let (name, n) = (names[i], c.buttons[i].echoes as usize);
            let times = l.plural(n, ["time", "times"], ["raz", "razy", "razy"]);
            let ms = ECHO.as_millis();
            match l.0 {
                true => say(
                    &format!("{name} przycisk klika sam."),
                    format!(
                        "Zgłosił drugie kliknięcie {times} w mniej niż {ms} ms od puszczenia. Palec tak szybko nie wraca, więc to zwykle zużyty przełącznik."
                    ),
                ),
                false => say(
                    &format!("{name} button clicks by itself."),
                    format!(
                        "It reported a second click {times} within {ms} ms of the release. No finger is that fast, so the switch is probably worn."
                    ),
                ),
            }
        } else if let Some(f) = fast {
            let most = limit.as_millis();
            match l.0 {
                true => say(
                    "Dwuklik działa.",
                    format!(
                        "Najszybszy miał {}. System uznaje dwa kliknięcia za dwuklik, gdy dzieli je najwyżej {most} ms.",
                        millis(f)
                    ),
                ),
                false => say(
                    "Double click works.",
                    format!(
                        "Your fastest took {}. The system accepts up to {most} ms between two clicks.",
                        millis(f)
                    ),
                ),
            }
        } else if used >= 10 {
            say(
                l.t(
                    "Single clicks are single.",
                    "Pojedyncze kliknięcia są pojedyncze.",
                ),
                l.t(
                    "The button added nothing of its own. Now try a double click.",
                    "Przycisk nic od siebie nie dodał. Spróbuj teraz dwukliku.",
                ),
            )
        } else {
            say(
                l.t("Click in the field.", "Klikaj w pole."),
                l.t(
                    "First a few times slowly, one click each, then double. A worn switch shows itself by clicking twice for one press.",
                    "Najpierw kilka razy powoli, po jednym kliknięciu, potem podwójnie. Zużyty przełącznik zdradzi się tym, że kliknie dwa razy za jednym wciśnięciem.",
                ),
            )
        };
        let mut y = headline(&p, r, r.top(), &v, pal) + 24.;
        let tall = (r.bottom() - y - 150.).clamp(190., 300.);
        let pad = Rect::from_min_size(pos2(r.left(), y), vec2(r.width() * 0.44, tall));
        self.gear.pad = Some(pad);
        let res = ui.interact(pad, Id::new("click-pad"), Sense::click());
        let name = l.t("Click here", "Klikaj tutaj");
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
        let c = &self.gear.input.clicks;
        let down = c.buttons.iter().any(|b| b.down);
        let bg = if down {
            pal.brand.gamma_multiply(0.22)
        } else {
            pal.hover
        };
        p.rect_filled(pad, 14, bg);
        art::kind(
            &p,
            Kind::Mouse,
            pad.center() - vec2(0., 22.),
            if down { 122. } else { 128. },
        );
        let s = match c.gaps.back() {
            Some((gap, _)) => format!(
                "{} {}",
                l.t("since the last one", "od poprzedniego"),
                millis(*gap)
            ),
            None => name.into(),
        };
        centered(
            &p,
            pos2(pad.center().x, pad.bottom() - 30.),
            &s,
            14.,
            true,
            pal.ink,
        );
        // The buttons with what they did.
        let side = Rect::from_min_max(pos2(pad.right() + 28., y), pos2(r.right(), pad.bottom()));
        let ends = [side.right() - 116., side.right() - 48., side.right()];
        for (x, s) in ends.iter().zip([
            l.t("clicks", "kliknięcia"),
            l.t("double", "dwukliki"),
            l.t("faults", "błędy"),
        ]) {
            right(&p, pos2(*x, y + 6.), s, 11.5, false, pal.sub);
        }
        let line = ((side.height() - 20.) / 6.).min(40.);
        for (i, name) in names.iter().enumerate() {
            let b = &c.buttons[i];
            let at = y + 20. + line * (i as f32 + 0.5);
            let c = if b.clicks > 0 { pal.ink } else { pal.faint };
            if b.down {
                p.circle_filled(pos2(side.left() - 12., at), 4., pal.brand);
            }
            text(&p, pos2(side.left(), at), name, 14., b.clicks > 0, c);
            right(&p, pos2(ends[0], at), &b.clicks.to_string(), 14., true, c);
            right(&p, pos2(ends[1], at), &b.doubles.to_string(), 14., true, c);
            let c = if b.echoes > 0 { pal.warn } else { c };
            right(&p, pos2(ends[2], at), &b.echoes.to_string(), 14., true, c);
        }
        let at = y + 20. + line * 5.5;
        let (up, down) = (c.wheel[0], c.wheel[1]);
        let ink = if up + down > 0 { pal.ink } else { pal.faint };
        text(
            &p,
            pos2(side.left(), at),
            l.t("Wheel", "Kółko"),
            14.,
            up + down > 0,
            ink,
        );
        let s = format!("↑ {up}   ↓ {down}");
        right(&p, pos2(side.right(), at), &s, 14., true, ink);
        y = pad.bottom() + 32.;
        // Every pause between two clicks on one scale of time.
        let title = l.t("Time between two clicks", "Czas między kliknięciami");
        text(&p, pos2(r.left(), y), title, 12., true, pal.sub);
        let line = rect(r.left(), y + 20., r.width(), 34.);
        let at =
            |ms: f32| line.left() + line.width() * ((ms / 10.).ln() / 200_f32.ln()).clamp(0., 1.);
        p.rect_filled(line, 8, pal.hover);
        let doubt = line.with_max_x(at(ECHO.as_secs_f32() * 1000.));
        p.rect_filled(doubt, 8, pal.warn.gamma_multiply(0.16));
        for ms in [20., 50., 100., 200., 500., 1000.] {
            let x = at(ms);
            p.vline(x, line.y_range(), Stroke::new(1.0_f32, pal.line));
            centered(
                &p,
                pos2(x, line.bottom() + 12.),
                &format!("{ms:.0} ms"),
                11.5,
                false,
                pal.sub,
            );
        }
        let x = at(limit.as_secs_f32() * 1000.);
        let edge = [pos2(x, line.top()), pos2(x, line.bottom())];
        p.extend(Shape::dashed_line(
            &edge,
            Stroke::new(1.6_f32, pal.ink),
            4.,
            3.,
        ));
        let s = l.t("limit of a double click", "granica dwukliku");
        right(&p, pos2(x + 44., line.top() - 9.), s, 11.5, false, pal.sub);
        let n = c.gaps.len();
        for (i, (gap, echo)) in c.gaps.iter().enumerate() {
            let c = if *echo { pal.warn } else { pal.brand };
            let last = i + 1 == n;
            let c = c.gamma_multiply(if last { 1. } else { 0.35 });
            let spot = pos2(at(gap.as_secs_f32() * 1000.), line.center().y);
            p.circle_filled(spot, if last { 7. } else { 5. }, c);
        }
        line.bottom() + 34.
    }
    fn keyboard(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let k = &self.gear.input.keys;
        let n = k.most.len();
        let echo = k.echoes.iter().max_by_key(|e| e.1);
        let v = if let Some(tip) = self.gear_others() {
            say(&tip.title, tip.body)
        } else if let Some((code, n)) = echo {
            let (key, ms) = (label(*code), ECHO.as_millis());
            let times = l.plural(*n as usize, ["time", "times"], ["raz", "razy", "razy"]);
            match l.0 {
                true => say(
                    &format!("Klawisz {key} pisze podwójnie."),
                    format!(
                        "Wrócił {times} w mniej niż {ms} ms od puszczenia, choć nikt go wtedy nie wcisnął. Czasem pomaga przedmuchanie, częściej winny jest przełącznik."
                    ),
                ),
                false => say(
                    &format!("The {key} key types twice."),
                    format!(
                        "It came back {times} within {ms} ms of its release, though nobody pressed it. Blowing out dust can help, more often the switch is worn."
                    ),
                ),
            }
        } else if n >= 3 {
            let keys = l.plural(n, ["key", "keys"], ["klawisz", "klawisze", "klawiszy"]);
            let word = match l.0 {
                true => format!("Najwięcej naraz: {keys}."),
                false => format!("Most at once: {keys}."),
            };
            let why = if n > 6 {
                l.t(
                    "More than six at once means the keyboard loses nothing in games. If a key lights up that you do not hold, that is ghosting.",
                    "Ponad sześć naraz oznacza, że w grach nic nie zginie. Jeśli zapali się klawisz, którego nie trzymasz, to właśnie ghosting.",
                )
            } else {
                l.t(
                    "Add more fingers. A key that you hold and that stays dark is lost, and one that lights up by itself is a ghost.",
                    "Dołóż kolejne palce. Klawisz, który trzymasz, a jest ciemny, przepadł, a ten, który świeci sam, to duch, czyli ghosting.",
                )
            };
            say(&word, why)
        } else {
            say(
                l.t("Hold several keys at once.", "Przytrzymaj kilka klawiszy naraz."),
                l.t(
                    "Each one should light up here. The keys do not control the program meanwhile. Hold Esc to leave the test.",
                    "Każdy powinien się tu zapalić. W tym czasie klawisze nie sterują programem. Przytrzymaj Esc, żeby wyjść z testu.",
                ),
            )
        };
        let mut y = headline(&p, r, r.top(), &v, pal) + 26.;
        let unit = ((r.width() - 20.) / 22.7).min(46.);
        let board = Rect::from_min_size(
            pos2(r.left(), y),
            vec2(22.7, 6.35) * unit + Vec2::splat(20.),
        );
        // A dark plate like the case of a real one, in both themes.
        let plate = if pal.dark {
            Color32::from_black_alpha(90)
        } else {
            Color32::from_rgb(38, 43, 50)
        };
        p.rect_filled(board, 12, plate);
        for c in caps() {
            let min = board.min + Vec2::splat(10.) + c.area.min.to_vec2() * unit;
            let cap = Rect::from_min_size(min, c.area.size() * unit).shrink(unit * 0.045);
            let (down, seen) = (k.down.contains(&c.code), k.seen.contains(&c.code));
            let round = unit * 0.16;
            let face = match (down, seen) {
                (true, _) => pal.brand.lerp_to_gamma(Color32::WHITE, 0.25),
                (_, true) => Color32::from_rgb(61, 108, 104),
                _ => Color32::from_rgb(62, 68, 77),
            };
            if down {
                // The light of the switch around a pressed key.
                p.rect_filled(
                    cap.expand(unit * 0.12),
                    round * 1.4,
                    pal.brand.gamma_multiply(0.45),
                );
            }
            p.rect_filled(cap, round, face.lerp_to_gamma(Color32::BLACK, 0.35));
            let lift = if down { 0.02 } else { 0.1 } * unit;
            let top = Rect::from_min_max(
                cap.min + vec2(unit * 0.04, 0.),
                cap.max - vec2(unit * 0.04, lift * 1.6),
            );
            p.rect_filled(top, round, face);
            let size = if c.label.chars().count() == 1 {
                0.34
            } else {
                0.24
            };
            let ink = if down {
                Color32::from_rgb(12, 16, 40)
            } else {
                Color32::from_white_alpha(225)
            };
            centered(&p, top.center(), c.label, (unit * size).max(7.), true, ink);
        }
        y = board.bottom() + 28.;
        let title = l.t("Try these together", "Spróbuj razem");
        text(&p, pos2(r.left(), y), title, 12., true, pal.sub);
        y += 24.;
        let wide = r.width() / 3.;
        for (i, ((name, _), done)) in COMBOS.iter().zip(k.combos).enumerate() {
            let at = pos2(r.left() + wide * (i % 3) as f32, y + 26. * (i / 3) as f32);
            let c = if done { pal.good } else { pal.faint };
            if done {
                draw(&p, Icon::Check, at + vec2(7., 0.), 14., 2.4, c)
            } else {
                p.circle_stroke(at + vec2(7., 0.), 5., Stroke::new(1.5_f32, c));
            }
            text(
                &p,
                at + vec2(22., 0.),
                name,
                13.,
                false,
                if done { pal.ink } else { pal.sub },
            );
        }
        y += 68.;
        let known = caps().iter().filter(|c| k.seen.contains(&c.code)).count();
        let mut all = vec![
            (
                k.down.len().to_string(),
                l.t("held now", "trzymane teraz"),
                pal.ink,
            ),
            (
                n.to_string(),
                l.t("most at once", "najwięcej naraz"),
                pal.ink,
            ),
            (
                format!("{known}/{}", caps().len()),
                l.t("keys checked", "sprawdzone klawisze"),
                pal.ink,
            ),
        ];
        if let Some(rate) = self.gear_declared(1) {
            let every = format!("{} ms", l.rate(1000. / f64::from(rate)));
            all.push((
                every,
                l.t("between reports, declared", "między raportami, z opisu"),
                pal.ink,
            ))
        }
        facts(&p, r, y, &all, pal)
    }
    /// The answer to a signal. It includes the person and the screen, so it only
    /// compares devices with each other.
    fn reaction(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().clone();
        let mouse = self.gear.test == Test::Mouse;
        let now = Instant::now();
        let go = self.gear.react.show(now);
        if let Phase::Wait(due) = self.gear.react.phase {
            ctx.request_repaint_after(due.saturating_duration_since(now))
        }
        let react = &self.gear.react;
        let v = match react.middle() {
            Some(m) if react.times.len() >= 3 => {
                let n = m.as_millis();
                let why = l.t(
                    "The middle of all tries. It holds your reflex, the device and the screen, so use it to compare two devices, not as the speed of one. Most people need 200 to 300 ms.",
                    "To środkowy wynik ze wszystkich prób. Mieści się w nim Twój refleks, urządzenie i ekran, więc porównuj nim dwa urządzenia, a nie oceniaj jednego. Większość ludzi potrzebuje od 200 do 300 ms.",
                );
                match l.0 {
                    true => say(&format!("Twój refleks to {n} ms."), why),
                    false => say(&format!("Your reaction takes {n} ms."), why),
                }
            }
            _ => say(
                l.t("Wait for the colour.", "Czekaj na kolor."),
                if mouse {
                    l.t(
                        "Click in the field to start. When it lights up, click as fast as you can. Three tries give a result.",
                        "Kliknij w pole, żeby zacząć. Gdy się zapali, kliknij jak najszybciej. Wynik będzie po trzech próbach.",
                    )
                } else {
                    l.t(
                        "Press any key to start. When the field lights up, press again as fast as you can. Three tries give a result.",
                        "Wciśnij dowolny klawisz, żeby zacząć. Gdy pole się zapali, wciśnij znowu jak najszybciej. Wynik będzie po trzech próbach.",
                    )
                },
            ),
        };
        let y = headline(&p, r, r.top(), &v, pal) + 26.;
        let pad = rect(
            r.left(),
            y,
            r.width(),
            (r.bottom() - y - 120.).clamp(180., 320.),
        );
        if mouse {
            self.gear.pad = Some(pad);
            let res = ui.interact(pad, Id::new("react-pad"), Sense::click());
            let name = l.t("Reaction field", "Pole refleksu");
            res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
        }
        let react = &self.gear.react;
        let (bg, ink, s) = match react.phase {
            _ if go => (TEAL, Color32::WHITE, l.t("Now!", "Teraz!").to_owned()),
            Phase::Wait(_) => (pal.solid().0, pal.solid().1, l.t("Wait…", "Czekaj…").into()),
            Phase::Early => (
                pal.warn.gamma_multiply(0.2),
                pal.warn,
                l.t("Too early. Try again.", "Za wcześnie. Jeszcze raz.")
                    .into(),
            ),
            _ => {
                let start = match mouse {
                    true => l.t("Click to start", "Kliknij, żeby zacząć"),
                    false => l.t("Press any key", "Wciśnij dowolny klawisz"),
                };
                let s = react.times.last().map_or(start.into(), |t| millis(*t));
                (pal.hover, pal.ink, s)
            }
        };
        p.rect_filled(pad, 16, bg);
        centered(&p, pad.center(), &s, 34., true, ink);
        if react.phase == Phase::Rest && !react.times.is_empty() {
            let s = match mouse {
                true => l.t(
                    "Click for the next try",
                    "Kliknij, żeby spróbować jeszcze raz",
                ),
                false => l.t(
                    "Any key for the next try",
                    "Dowolny klawisz to kolejna próba",
                ),
            };
            let at = pad.center() + vec2(0., 34.);
            centered(&p, at, s, 14., false, pal.sub);
        }
        let y = pad.bottom() + 24.;
        if react.times.is_empty() {
            return y;
        }
        let best = react.times.iter().min().copied().unwrap_or_default();
        let all = [
            (
                react.times.len().to_string(),
                l.t("tries", "próby"),
                pal.ink,
            ),
            (millis(best), l.t("best", "najlepszy"), pal.ink),
            (
                millis(react.middle().unwrap_or_default()),
                l.t("in the middle", "środkowy"),
                pal.ink,
            ),
        ];
        facts(&p, r, y, &all, pal)
    }
    fn gear_fault(&self, f: &Fault, records: bool) -> Verdict {
        let l = self.lang;
        match f {
            Fault::Denied => say(
                l.t("No permission.", "Brak zgody."),
                l.t(
                    "The system keeps the microphone from programs. In Windows open Settings, Privacy, Microphone and let desktop apps use it.",
                    "System nie daje programom mikrofonu. W Windows otwórz Ustawienia, Prywatność, Mikrofon i pozwól aplikacjom klasycznym z niego korzystać.",
                ),
            ),
            Fault::Gone => say(
                l.t("The device is gone.", "Urządzenie zniknęło."),
                l.t("Plug it in again or choose another one.", "Wepnij je ponownie albo wybierz inne."),
            ),
            Fault::Busy => say(
                l.t("Another program holds it.", "Zajął je inny program."),
                if records {
                    l.t("Close the program that records and try again.", "Zamknij program, który nagrywa, i spróbuj ponownie.")
                } else {
                    l.t("Close the program that plays and try again.", "Zamknij program, który odtwarza, i spróbuj ponownie.")
                },
            ),
            Fault::Other(s) => say(l.t("That did not work.", "Nie udało się."), s.clone()),
        }
    }
    fn microphone(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().clone();
        let Some(sound) = &self.gear.sound else {
            return r.top();
        };
        let board = sound.board();
        let (doing, rate) = (board.doing, board.rate.max(1) as usize);
        let full = board.take.len() >= rate * LONGEST;
        if doing != Doing::Nothing {
            ctx.request_repaint_after(Duration::from_millis(33))
        }
        let levels = (doing != Doing::Recording)
            .then(|| Levels::of(&board.take, board.rate))
            .flatten();
        let v = if let Some(f) = &board.fault {
            self.gear_fault(f, true)
        } else if doing == Doing::Recording {
            say(
                l.t("Say something.", "Powiedz coś."),
                l.t(
                    "Speak as you do in a call, and stay quiet for a second in between.",
                    "Mów tak jak w rozmowie, a pomiędzy zdaniami przez sekundę bądź cicho.",
                ),
            )
        } else if let Some(v) = levels {
            let over = v.voice - v.noise;
            if v.peak < -60. {
                say(
                    l.t("Silence.", "Cisza."),
                    l.t(
                        "The microphone sent nothing. Look for a mute button on it, and in Windows check Settings, Privacy, Microphone.",
                        "Mikrofon nic nie przekazał. Poszukaj na nim przycisku wyciszenia, a w Windows zajrzyj do Ustawienia, Prywatność, Mikrofon.",
                    ),
                )
            } else if v.clipped {
                say(
                    l.t("Too loud.", "Za głośno."),
                    l.t(
                        "The tops of the waves are cut off, which sounds like crackling. Turn the input level down in the system or move back a little.",
                        "Szczyty fal są ucięte i głos trzeszczy. Zmniejsz poziom wejścia w systemie albo odsuń się trochę.",
                    ),
                )
            } else if v.voice < -42. {
                say(
                    l.t("Too quiet.", "Za cicho."),
                    l.t(
                        "Come closer or turn the input level up in the system.",
                        "Podejdź bliżej albo zwiększ poziom wejścia w systemie.",
                    ),
                )
            } else if over < 15. {
                say(
                    l.t("A lot of noise.", "Dużo szumu."),
                    l.t(
                        "Your voice hardly rises above the background. Come closer to the microphone and turn its level down, then the room gets quieter too.",
                        "Głos ledwo wystaje ponad tło. Podejdź bliżej mikrofonu i zmniejsz jego poziom, wtedy ucichnie też pokój.",
                    ),
                )
            } else {
                let n = format!("{over:.0}");
                match l.0 {
                    true => say(
                        "Dobrze Cię słychać.",
                        format!(
                            "Głos jest o {n} dB głośniejszy od szumu tła. Posłuchaj nagrania, bo ucho oceni barwę lepiej niż liczby."
                        ),
                    ),
                    false => say(
                        "You come through well.",
                        format!(
                            "Your voice is {n} dB louder than the background noise. Listen to the recording, ears judge the tone better than numbers."
                        ),
                    ),
                }
            }
        } else {
            say(
                l.t("Record a short test.", "Nagraj krótką próbkę."),
                l.t(
                    "Up to 8 seconds. The recording stays in memory and disappears when you leave this test. It is not saved or sent anywhere.",
                    "Najwyżej 8 sekund. Nagranie zostaje w pamięci i znika, gdy wyjdziesz z tego testu. Nigdzie się nie zapisuje ani nie wysyła.",
                ),
            )
        };
        let mut y = headline(&p, r, r.top(), &v, pal) + 28.;
        let area = rect(
            r.left(),
            y,
            r.width(),
            (r.bottom() - y - 190.).clamp(130., 240.),
        );
        p.rect_filled(area, 14, pal.hover);
        let room = area.shrink2(vec2(16., 14.));
        let mid = room.center().y;
        p.hline(room.x_range(), mid, Stroke::new(1.0_f32, pal.line));
        // One bar for every few pixels, as loud as its piece of the recording.
        let step = 5.;
        let bars = (room.width() / step) as usize;
        let piece = (rate * LONGEST / bars.max(1)).max(1);
        let played = matches!(doing, Doing::Playing).then_some(board.at / piece);
        for (i, part) in board.take.chunks(piece).take(bars).enumerate() {
            let high = part.iter().fold(0_f32, |a, v| a.max(v.abs()));
            let c = if high > 0.985 {
                pal.warn
            } else if played.is_some_and(|n| i > n) {
                pal.faint.gamma_multiply(0.6)
            } else {
                pal.brand
            };
            // Quiet sounds would be invisible on a straight scale.
            let h = (high.sqrt() * room.height()).max(2.);
            let x = room.left() + step * i as f32 + 1.;
            p.rect_filled(rect(x, mid - h * 0.5, step - 2., h), 1, c);
        }
        for s in 0..=LONGEST {
            let x = room.left() + room.width() * s as f32 / LONGEST as f32;
            centered(
                &p,
                pos2(x, area.bottom() + 13.),
                &format!("{s} s"),
                11.5,
                false,
                pal.sub,
            );
        }
        y = area.bottom() + 42.;
        let has = !board.take.is_empty();
        if doing == Doing::Recording {
            // The strength of the last moment, from very quiet to too loud.
            let tail = board.take.len().saturating_sub(rate / 20);
            let part = (level(&board.take[tail..]) + 60.) / 60.;
            let show = ctx.animate_value_with_time(Id::new("level"), part.clamp(0., 1.), 0.08);
            let c = if part > 0.93 { ORANGE } else { TEAL };
            let bar = rect(r.left(), y, r.width() * 0.55, 14.);
            vial(&p, bar, show, c, pal);
            let s = l.t("level right now", "poziom w tej chwili");
            let at = pos2(bar.right() + 14., bar.center().y);
            text(&p, at, s, 12., false, pal.sub);
        }
        drop(board);
        if doing == Doing::Recording {
            if full {
                sound.quiet()
            }
        } else if has {
            let name = match doing {
                Doing::Playing => l.t("Stop playing", "Zatrzymaj odtwarzanie"),
                _ => l.t("Play the recording", "Odtwórz nagranie"),
            };
            if link(ui, "gear-play", pos2(r.left(), y + 7.), name, pal.brand).clicked() {
                if doing == Doing::Playing {
                    sound.quiet()
                } else {
                    sound.play()
                }
            }
        }
        y += 44.;
        let Some(v) = levels.filter(|v| v.peak >= -60.) else {
            return y;
        };
        let warn = |bad| if bad { pal.warn } else { pal.ink };
        let all = [
            (
                format!("{:.0} dB", v.voice),
                l.t("your voice", "Twój głos"),
                warn(v.voice < -42.),
            ),
            (
                format!("{:.0} dB", v.noise),
                l.t("background noise", "szum tła"),
                warn(v.voice - v.noise < 15.),
            ),
            (
                format!("{:.0} dB", v.peak),
                l.t(
                    "loudest moment, 0 is the limit",
                    "najgłośniej, 0 to granica",
                ),
                warn(v.clipped),
            ),
        ];
        facts(&p, r, y, &all, pal)
    }
    fn tones(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().clone();
        let chosen = self.gear.chosen[Test::Sound as usize].clone();
        let g = &mut self.gear;
        let Some(sound) = &g.sound else {
            return r.top();
        };
        let (doing, fault) = {
            let b = sound.board();
            (b.doing, b.fault.clone())
        };
        let on = doing == Doing::Tone;
        let now = sound.knobs.now();
        if g.sweep && on && now >= HIGH * 0.999 {
            g.heard = Some(HIGH);
            g.sweep = false;
            sound.quiet()
        }
        if !on {
            g.sweep = false
        }
        let h = if g.sweep && now > 0. { now } else { g.hertz };
        if on {
            ctx.request_repaint_after(Duration::from_millis(16))
        }
        let about = match h {
            h if h < 60. => l.t(
                "The lowest bass. You feel it more than you hear it, and small headphones stay silent.",
                "Najniższy bas. Bardziej go czuć, niż słychać, a małe słuchawki tu milczą.",
            ),
            h if h < 250. => l.t("Bass: kick drums, engines, explosions.", "Bas: stopa perkusji, silniki, wybuchy."),
            h if h < 2000. => l.t("The middle: voices and most instruments.", "Środek: głosy i większość instrumentów."),
            h if h < 6000. => l.t(
                "The upper middle: consonants, and footsteps in games.",
                "Wyższy środek: spółgłoski, a w grach kroki.",
            ),
            h if h < 12000. => l.t("Treble: cymbals and hissing.", "Wysokie tony: talerze i syczenie."),
            _ => l.t(
                "The highest tones. People stop hearing them with age, that is normal.",
                "Najwyższe tony. Z wiekiem przestaje się je słyszeć i to normalne.",
            ),
        };
        let heard = g.heard.filter(|_| !on);
        let v = if let Some(f) = &fault {
            self.gear_fault(f, false)
        } else if let Some(h) = heard {
            let top = hertz(l, h);
            let why = l.t(
                "Young ears reach 17 to 20 kHz, later it is less every year. Many wireless headphones also end near 16 kHz.",
                "Młode uszy sięgają 17–20 kHz, potem z każdym rokiem mniej. Wiele bezprzewodowych słuchawek też kończy się w okolicy 16 kHz.",
            );
            match l.0 {
                true => say(&format!("Słychać do {top}."), why),
                false => say(&format!("You hear up to {top}."), why),
            }
        } else {
            say(&hertz(l, h), about)
        };
        let mut y = headline(&p, r, r.top(), &v, pal) + 22.;
        // The tone as a wave that gets denser with its pitch.
        let area = rect(
            r.left(),
            y,
            r.width(),
            (r.bottom() - y - 306.).clamp(90., 200.),
        );
        p.rect_filled(area, 14, pal.hover);
        let g = &mut self.gear;
        let waves = 1.5 * 40_f32.powf(part(h));
        let loud = 0.25 + 0.7 * f32::from(g.volume) / 100.;
        let time = if on && self.settings.motion {
            ctx.input(|i| i.time) as f32 * 0.9
        } else {
            0.
        };
        let room = area.shrink2(vec2(2., 14.));
        let line = (0..=room.width() as usize).map(|x| {
            let at = x as f32 / room.width();
            // It fades at both ends, like a string that is held there.
            let hold = (at * (1. - at) * 8.).min(1.);
            let v = ((at * waves - time.fract()) * std::f32::consts::TAU).sin();
            pos2(
                room.left() + x as f32,
                room.center().y - v * hold * loud * room.height() * 0.5,
            )
        });
        let c = if on { pal.brand } else { pal.faint };
        p.add(Shape::line(
            line.collect(),
            Stroke::new(if on { 3.0_f32 } else { 2. }, c),
        ));
        y = area.bottom() + 28.;
        let track = rect(r.left(), y, r.width(), 28.);
        let name = l.t("Pitch", "Wysokość dźwięku");
        if pitches(ui, track, &mut g.hertz, h, name, pal) {
            g.sweep = false;
            g.heard = None
        }
        y += 74.;
        let some = [40., 100., 440., 1000., 4000., 8000., 12000., 16000.];
        let names = some.map(|h| hertz(l, h));
        let items: Vec<_> = some
            .iter()
            .copied()
            .zip(names.iter().map(String::as_str))
            .collect();
        let before = g.hertz;
        words(
            ui,
            "gear-pitch",
            pos2(r.left(), y),
            &mut g.hertz,
            &items,
            pal,
        );
        if before != g.hertz {
            g.sweep = false;
            g.heard = None
        }
        y += 50.;
        let sides = [
            (Side::Left, l.t("Left", "Lewa")),
            (Side::Both, l.t("Both", "Obie")),
            (Side::Right, l.t("Right", "Prawa")),
        ];
        let end = words(ui, "gear-side", pos2(r.left(), y), &mut g.side, &sides, pal);
        let x = end + 28.;
        let name = l.t("Volume", "Głośność");
        let w = text(&p, pos2(x, y), name, 13., false, pal.sub);
        let bar = Rect::from_min_max(
            pos2(x + w + 12., y - 14.),
            pos2(r.right().min(x + w + 330.), y + 14.),
        );
        slider(ui, "gear-volume", bar, &mut g.volume, name, pal);
        y += 46.;
        if !chosen.is_empty() {
            let s = l.t("Sweep from 20 Hz to 20 kHz", "Przejedź od 20 Hz do 20 kHz");
            if !g.sweep && link(ui, "gear-sweep", pos2(r.left(), y), s, pal.ink).clicked() {
                g.sweep = true;
                g.heard = None;
                if let Some(s) = &g.sound {
                    s.knobs.sweep.store(true, Ordering::Relaxed);
                    s.tone(&chosen)
                }
            }
        }
        if g.sweep {
            let s = l.t(
                "Press the button on the left when the sound is gone.",
                "Naciśnij przycisk po lewej, gdy dźwięk zniknie.",
            );
            text(&p, pos2(r.left(), y), s, 13.5, true, pal.ink);
        }
        y += 22.;
        let s = l.t(
            "Start quietly, above all with headphones on. High tones seem quieter than they are.",
            "Zaczynaj cicho, zwłaszcza w słuchawkach. Wysokie tony wydają się cichsze, niż są.",
        );
        y += para(&p, pos2(r.left(), y), s, 12.5, false, r.width(), pal.sub);
        if let Some(s) = &g.sound {
            let k = &s.knobs;
            k.set(g.hertz, g.volume);
            k.left.store(g.side != Side::Right, Ordering::Relaxed);
            k.right.store(g.side != Side::Left, Ordering::Relaxed);
            k.sweep.store(g.sweep, Ordering::Relaxed);
        }
        y
    }
}
/// A slider over all tones, with the usual marks. `show` is what plays now.
fn pitches(ui: &mut Ui, r: Rect, value: &mut f32, show: f32, name: &str, pal: Palette) -> bool {
    let res = ui.interact(r, Id::new("gear-pitches"), Sense::click_and_drag());
    let (from, to) = (r.left() + 15., r.right() - 15.);
    let mut used = false;
    if let Some(m) = res.interact_pointer_pos() {
        let h = pitch((m.x - from) / (to - from));
        // Round numbers are easier to talk about.
        let step = 10_f32.powf(h.log10().floor() - 1.);
        *value = (h / step).round() * step;
        used = true
    }
    if res.has_focus() {
        let filter = EventFilter {
            horizontal_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(res.id, filter));
        let by = |k| ui.input(|i| i.num_presses(k)) as i32;
        let n = by(Key::ArrowRight) - by(Key::ArrowLeft);
        if n != 0 {
            // A twelfth of an octave, like the next key of a piano.
            *value = (*value * 2_f32.powf(n as f32 / 12.)).clamp(LOW, HIGH);
            used = true
        }
    }
    let v = f64::from(*value);
    res.widget_info(|| WidgetInfo::slider(true, v, name));
    let p = ui.painter();
    let at = |h: f32| from + (to - from) * part(h);
    let line = Rect::from_center_size(r.center(), vec2(r.width(), 6.));
    p.rect_filled(line, 3, pal.line);
    p.rect_filled(line.with_max_x(at(show)), 3, pal.brand);
    for (h, s) in [
        (20., "20"),
        (50., "50"),
        (100., "100"),
        (200., "200"),
        (500., "500"),
        (1000., "1k"),
        (2000., "2k"),
        (5000., "5k"),
        (10000., "10k"),
        (20000., "20k"),
    ] {
        p.vline(
            at(h),
            r.bottom() + 1.0..=r.bottom() + 6.,
            Stroke::new(1.0_f32, pal.faint),
        );
        centered(p, pos2(at(h), r.bottom() + 15.), s, 11.5, false, pal.sub);
    }
    let knob = Rect::from_center_size(pos2(at(show), r.center().y), vec2(30., 22.));
    let shade = Color32::from_black_alpha(46);
    p.rect_filled(knob.translate(vec2(0., 1.5)), 11, shade);
    p.rect_filled(knob, 11, Color32::WHITE);
    let ring = if res.has_focus() { pal.brand } else { shade };
    p.rect_stroke(knob, 11, Stroke::new(1.2_f32, ring), StrokeKind::Inside);
    used
}
