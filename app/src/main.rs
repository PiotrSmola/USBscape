#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod art;
mod audio;
mod bench;
mod cable;
mod demo;
mod export;
mod gear;
mod glass;
mod health;
mod history;
mod icons;
mod input;
mod inspector;
mod map;
mod panel;
mod platform;
mod pump;
mod settings;
#[cfg(test)]
mod tests;
mod theme;
mod tour;
mod widgets;
mod window;
mod words;
mod worker;

use disk_bench::{Failure, Profile, Progress, Sample};
use egui::{self, Context, Pos2, Rect, Vec2, ViewportCommand as Cmd, vec2};
use glass::{Engine, Finish};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};
use storage::{Cable, Change, Label, Quality, Record, Settings, Store, Theme};
use theme::Palette;
use usb_core::{Advice, Capture, Details, Snapshot, Volume};
use worker::{Eject, Mail, Msg, Request};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
enum Page {
    #[default]
    Map,
    Bench,
    History,
    Settings,
}
/// At most one window exists. With none, the process only waits for messages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Surface {
    Window,
    Panel,
    Toast,
}
/// How soon changes on the desktop have to show through the glass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Pace {
    Panel,
    /// So much blur that nobody can see single pictures of a film.
    Window,
    /// To save power.
    Calm,
}
/// Fast screens show each picture several times, so that a mouse move does not
/// cost twice or four times as much there. The result stays around 60 a second.
fn stride(hertz: u32) -> u32 {
    ((hertz as f32 / 66.).round() as u32).max(1)
}
#[derive(Clone, Copy, Debug)]
#[cfg_attr(unix, allow(dead_code))]
enum Action {
    Toggle,
    Map,
    Test,
    Settings,
    Quit,
    KeyError,
}
/// Sizes of the panel and the toast in points.
const PANEL: [f32; 2] = [720., 596.];
const TOAST: [f32; 2] = [392., 204.];
/// Where the system put a panel or toast, in points from the window corner.
#[derive(Clone)]
struct Place {
    size: Vec2,
    pane: Rect,
    /// The tray icon, when the panel can flow out of it.
    icon: Option<Rect>,
    /// The window corner on the screen, in pixels.
    corner: Option<Vec2>,
    /// Pixels in one point.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    scale: f32,
    /// What was on the screen behind the window.
    #[cfg_attr(unix, allow(dead_code))]
    behind: Option<glass::Shot>,
}
struct MapState {
    zoom: f32,
    pan: Vec2,
    folded: HashSet<String>,
    empty_hidden: bool,
    internal: bool,
    disks: bool,
    filters: bool,
    lens: bool,
    fit: bool,
    size: Vec2,
    /// When the suggested port started to pulse.
    pulse: Instant,
    /// Pan until the selection is visible.
    reveal: bool,
    /// Assistant panel closed by the user.
    quiet: bool,
    /// Ports whose device just arrived, and cards that just left.
    fresh: HashSet<String>,
    ghosts: Vec<(Pos2, String, Instant)>,
    seen: HashMap<String, (Pos2, String)>,
    /// Where the chosen port and its device are in the window.
    mark: Option<Rect>,
}
impl Default for MapState {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: Vec2::ZERO,
            folded: HashSet::new(),
            empty_hidden: false,
            internal: false,
            disks: false,
            filters: false,
            lens: false,
            fit: true,
            size: Vec2::ZERO,
            pulse: Instant::now(),
            reveal: false,
            quiet: false,
            fresh: HashSet::new(),
            ghosts: vec![],
            seen: HashMap::new(),
            mark: None,
        }
    }
}
#[derive(Clone, Default)]
struct TestTarget {
    volume: Volume,
    record: Record,
}
struct Consent {
    target: TestTarget,
    bytes: u64,
    typed: String,
    checked: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mode {
    #[default]
    Drive,
    Health,
    Cable,
    Gear,
}
#[derive(Default)]
struct Bench {
    target: String,
    profile: Profile,
    mode: Mode,
    consent: Option<Consent>,
    active: Option<(TestTarget, Arc<AtomicBool>)>,
    samples: Vec<Sample>,
    progress: Option<Progress>,
    result: Option<Record>,
    error: Option<Failure>,
}
/// A line at the bottom of the window, sometimes with one thing to do.
struct Notice {
    text: String,
    action: Option<(String, Deed)>,
    since: Instant,
}
#[derive(Clone)]
enum Deed {
    Reveal(std::path::PathBuf),
    Eject(Eject),
}
struct Toast {
    port: String,
    title: String,
    body: String,
    test: bool,
}
/// A device in the menu of the tray icon.
#[derive(Clone, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct Line {
    port: String,
    text: String,
    /// Slower than it could be, or not working.
    odd: bool,
}
#[derive(Clone, Copy)]
struct Lang(bool);
impl Lang {
    fn t<'a>(self, en: &'a str, pl: &'a str) -> &'a str {
        if self.0 { pl } else { en }
    }
}
struct App {
    settings: Settings,
    saved: Settings,
    store: Option<Arc<Store>>,
    labels: BTreeMap<String, Label>,
    history: Vec<Record>,
    log: Vec<storage::Event>,
    cables: Vec<Cable>,
    lang: Lang,
    pal: Palette,
    engine: Option<Engine>,
    /// Animations, transparency, and power for full effects.
    effects: (bool, bool, bool),
    /// Smoothed frame time in milliseconds.
    frame_ms: f32,
    snap: Arc<Snapshot>,
    advice: Vec<Advice>,
    capture: Option<Arc<Capture>>,
    replay: bool,
    demo: bool,
    select: String,
    label: String,
    search: String,
    details: BTreeMap<String, Details>,
    technical: bool,
    page: Page,
    connections: bool,
    map: MapState,
    case: bool,
    bench: Bench,
    cable: cable::State,
    health: health::State,
    gear: gear::State,
    /// The list of ports to join with the chosen one is open.
    joining: bool,
    req: Sender<Request>,
    mail: Mail,
    inbox: Receiver<Msg>,
    tray: bool,
    surface: Option<Surface>,
    want: Option<Surface>,
    place: Option<Place>,
    behind: Option<glass::Backdrop>,
    /// Whether the desktop is being followed, and calmly.
    live: Option<Pace>,
    /// When it first showed through.
    shone: Option<Instant>,
    window_size: Option<Vec2>,
    /// The panel is ready but out of sight, so that a click only has to show it.
    parked: bool,
    /// Whether a panel can wait like that. Not after the system refused it.
    parking: bool,
    /// Frames that the waiting panel still draws, so that its pictures and
    /// letters are on the graphics card before anyone looks.
    warm: u8,
    /// When the last frame began.
    drawn: Instant,
    /// How long that frame waited on purpose.
    rested: Duration,
    /// The frame that may be seen first.
    reveal: u64,
    pinned: bool,
    quit: bool,
    /// Bring the open window to the front.
    raise: bool,
    opened: Instant,
    closed: Option<Instant>,
    focused: bool,
    notice: Option<Notice>,
    toast: Option<Toast>,
    plot: Option<bench::Plot>,
    needs: Rc<RefCell<pump::Needs>>,
    recent: String,
    tour: Option<tour::Tour>,
    /// Changes since this version are on show.
    news: Option<String>,
}
impl App {
    fn new(
        settings: Settings,
        store: Option<Arc<Store>>,
        req: Sender<Request>,
        mail: Mail,
        inbox: Receiver<Msg>,
    ) -> Self {
        let db = store.as_ref();
        let lang = Lang(settings.polish);
        let mut app = Self {
            labels: db.and_then(|d| d.labels().ok()).unwrap_or_default(),
            history: db.and_then(|d| d.history().ok()).unwrap_or_default(),
            log: db.and_then(|d| d.events().ok()).unwrap_or_default(),
            cables: db.and_then(|d| d.cables().ok()).unwrap_or_default(),
            saved: settings.clone(),
            settings,
            store,
            lang,
            pal: Palette::new(false),
            engine: None,
            effects: platform::effects(),
            frame_ms: 0.,
            snap: Arc::default(),
            advice: vec![],
            capture: None,
            replay: false,
            demo: false,
            select: String::new(),
            label: String::new(),
            search: String::new(),
            details: BTreeMap::new(),
            technical: false,
            page: Page::Map,
            connections: false,
            map: MapState::default(),
            case: false,
            bench: Bench::default(),
            cable: cable::State::default(),
            health: health::State::default(),
            gear: gear::State::default(),
            joining: false,
            req,
            mail,
            inbox,
            tray: false,
            surface: None,
            want: Some(Surface::Window),
            place: None,
            behind: None,
            live: None,
            shone: None,
            window_size: None,
            parked: false,
            parking: platform::parks(),
            warm: 0,
            drawn: Instant::now(),
            rested: Duration::ZERO,
            reveal: 0,
            pinned: false,
            quit: false,
            raise: false,
            opened: Instant::now(),
            closed: None,
            focused: false,
            notice: None,
            toast: None,
            plot: None,
            needs: Rc::default(),
            recent: String::new(),
            tour: None,
            news: None,
        };
        // Without glass there was no first question to answer, but there is data.
        let used = app.settings.welcomed
            || !app.log.is_empty()
            || !app.history.is_empty()
            || !app.labels.is_empty();
        tour::recall(&mut app.settings, used);
        app.saved = app.settings.clone();
        if app.store.is_none() && !cfg!(test) {
            app.say(lang.t(
                "Local storage is unavailable. Changes last until you close the app.",
                "Pamięć lokalna jest niedostępna. Zmiany znikną po zamknięciu aplikacji.",
            ));
        }
        app
    }
    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            action: None,
            since: Instant::now(),
        });
    }
    fn trouble(&mut self, e: impl std::fmt::Display) {
        let e = e.to_string();
        if let Some(db) = &self.store {
            db.log(&e)
        }
        let what = self.lang.t("That did not work", "Nie udało się");
        self.say(format!("{what}: {e}"));
    }
    fn motion(&self) -> bool {
        self.settings.motion && self.effects.0
    }
    /// A panel or notification without a picture of the desktop, on a system
    /// that lets the real one show around it.
    fn floats(&self) -> bool {
        platform::SHEER
            && self.behind.is_none()
            && !self.demo
            && matches!(self.surface, Some(Surface::Panel | Surface::Toast))
    }
    fn finish(&self) -> Finish {
        match self.settings.quality {
            _ if self.floats() => Finish::Flat,
            Quality::Flat => Finish::Flat,
            Quality::Matte => Finish::Matte,
            Quality::Glass => Finish::Glass,
            Quality::Auto => match &self.engine {
                Some(e) if self.effects.1 && !e.software() => {
                    if self.effects.2 && self.frame_ms < 8. {
                        Finish::Glass
                    } else {
                        Finish::Matte
                    }
                }
                _ => Finish::Flat,
            },
        }
    }
    fn select(&mut self, key: &str) {
        if self.select != key {
            self.technical = self.settings.expert;
            self.joining = false;
        }
        self.map.reveal = true;
        self.select = key.into();
        self.label = self
            .labels
            .get(key)
            .map(|l| l.name.clone())
            .unwrap_or_default();
        self.ask_selected();
    }
    /// The selected device, and for a hub also what draws power from it.
    fn ask_selected(&self) {
        self.ask_details(&self.select);
        let hub = self
            .snap
            .find(&self.select)
            .and_then(|p| p.device.as_ref()?.hub.as_ref());
        for child in hub.into_iter().flat_map(|h| &h.ports) {
            self.ask_details(&child.key)
        }
    }
    fn ask_details(&self, key: &str) {
        if let Some(p) = self.snap.find(key)
            && p.device.is_some()
            && !self.replay
            && !self.details.contains_key(key)
        {
            let port = Box::new(p.clone());
            let _ = self.req.send(Request::Details(self.snap.generation, port));
        }
    }
    fn label_port(&mut self, key: &str, label: Label) {
        if let Some(db) = &self.store
            && let Err(e) = db.label(key, &label)
        {
            self.trouble(e)
        }
        self.labels.insert(key.into(), label);
    }
    fn power(&self, key: &str) -> Option<u16> {
        self.details.get(key)?.power_ma
    }
    /// Details arrive after the scan and can reveal a higher top speed.
    fn enrich(&mut self) {
        fn walk(hub: &mut usb_core::Hub, details: &BTreeMap<String, Details>) {
            for p in &mut hub.ports {
                let Some(d) = &mut p.device else { continue };
                if let Some(max) = details.get(&p.key).and_then(|f| f.max_speed) {
                    d.max_speed = d.max_speed.max(max)
                }
                if let Some(h) = &mut d.hub {
                    walk(h, details)
                }
            }
        }
        for h in &mut Arc::make_mut(&mut self.snap).roots {
            walk(h, &self.details)
        }
        let advice = self.snap.advice(|k| self.power(k));
        if self.advice != advice {
            self.map.pulse = Instant::now();
            self.advice = advice
        }
        let level = self.level();
        if self.tray {
            platform::status(level, || self.lines())
        }
    }
    /// Every device in a few words, for menus that the system draws.
    fn lines(&self) -> Vec<Line> {
        let ports = self.snap.ports().into_iter();
        ports
            .filter_map(|p| {
                let d = p.device.as_ref()?;
                let slow = self.advice.iter().any(|a| a.subject() == p.key);
                Some(Line {
                    port: p.key.clone(),
                    text: format!("{}  {}", d.id.name, self.lang.link(d)),
                    odd: slow || d.failed(),
                })
            })
            .collect()
    }
    /// Badge of the tray icon: 0 fine, 1 slower than possible, 2 failed.
    fn level(&self) -> u8 {
        let failed = |p: &&usb_core::Port| p.device.as_ref().is_some_and(|d| d.failed());
        if self.snap.ports().iter().any(failed) {
            2
        } else {
            u8::from(!self.advice.is_empty())
        }
    }
    /// Make one socket of the ports that the owner of the computer joined.
    fn unite(&self, snap: &mut Arc<Snapshot>) {
        for (key, label) in &self.labels {
            if let Some(other) = &label.pair {
                Arc::make_mut(snap).unite(key, other);
            }
        }
    }
    /// Join two ports to one socket, or with None split them again.
    fn pair(&mut self, one: &str, two: Option<&str>) {
        let number = |k: &str| self.snap.find(k).map(|p| p.number);
        // The lower number owns the key, as with pairs from the firmware.
        let (own, other) = match two {
            Some(two) if number(two) < number(one) => (two, Some(one)),
            _ => (one, two),
        };
        let mut label = self.labels.get(own).cloned().unwrap_or_default();
        label.pair = other.map(str::to_owned);
        if let Some(name) = other.and_then(|k| self.labels.get(k)).map(|l| &l.name)
            && label.name.is_empty()
        {
            label.name = name.clone()
        }
        let (own, other) = (own.to_owned(), other.map(str::to_owned));
        self.label_port(&own, label);
        self.joining = false;
        let Some(capture) = self.capture.clone() else {
            return;
        };
        let mut snap = Arc::new(capture.decode(self.snap.generation));
        self.unite(&mut snap);
        self.snap = snap;
        // They are stored by port, and the devices may have another one now.
        self.details.clear();
        self.facts();
        self.enrich();
        self.ask_fast();
        if other.is_some_and(|k| k == self.select) || self.snap.find(&self.select).is_none() {
            self.select.clear()
        }
        self.select(&own);
        let ports: HashSet<_> = self.snap.ports().iter().map(|p| p.key.clone()).collect();
        self.map.seen.retain(|k, _| ports.contains(k));
    }
    /// Unix reads details during the scan.
    fn facts(&mut self) {
        for p in self.snap.ports() {
            if let Some(f) = p.device.as_ref().and_then(|d| d.id.facts.as_ref()) {
                self.details.insert(p.key.clone(), f.clone());
            }
        }
    }
    /// Details of devices that the port assistant needs to know better.
    fn ask_fast(&self) {
        for p in self.snap.ports() {
            let Some(d) = &p.device else { continue };
            let hungry = d.hub.as_ref().is_some_and(|h| h.bus_powered);
            if d.speed >= usb_core::Speed::Super {
                self.ask_details(&p.key)
            }
            for child in d.hub.iter().filter(|_| hungry).flat_map(|h| &h.ports) {
                self.ask_details(&child.key)
            }
        }
    }
    fn scanned(&mut self, capture: Arc<Capture>, mut snap: Arc<Snapshot>) {
        self.unite(&mut snap);
        let first = self.snap.generation == 0;
        let old = std::mem::replace(&mut self.snap, snap);
        let diff = self.snap.diff(&old);
        self.capture = Some(capture);
        for k in diff.added.iter().chain(&diff.removed).chain(&diff.changed) {
            self.details.remove(k);
        }
        self.facts();
        self.enrich();
        if first {
            self.map.fit = true;
        } else {
            self.record(&old, &diff);
            self.map.fresh.extend(diff.added.iter().cloned());
            for k in &diff.removed {
                if let Some((pos, name)) = self.map.seen.remove(k) {
                    self.map.ghosts.push((pos, name, Instant::now()))
                }
            }
        }
        self.ask_fast();
        let gone = self
            .snap
            .find(&self.select)
            .is_none_or(|p| p.device.is_none());
        if gone && diff.removed.contains(&self.select) || self.snap.find(&self.select).is_none() {
            self.select.clear()
        }
        self.ask_selected();
        if self.surface == Some(Surface::Panel) {
            self.pick()
        }
        if let Some((t, stop)) = &self.bench.active
            && !self.present(t)
        {
            stop.store(true, Ordering::Relaxed)
        }
        if self
            .bench
            .consent
            .as_ref()
            .is_some_and(|c| !self.present(&c.target))
        {
            self.bench.consent = None;
            self.bench.error = Some(Failure::Changed)
        }
        // A volume can be mounted some time after its drive appears.
        self.cable_scan(diff.added.iter().chain(&diff.changed));
        if !first {
            self.announce(&diff)
        }
    }
    /// Select something useful for the panel.
    fn pick(&mut self) {
        if !self.select.is_empty() {
            return;
        }
        let ports = self.snap.ports();
        let best = ports
            .iter()
            .filter(|p| p.device.is_some())
            .max_by_key(|p| p.device.as_ref().map(|d| (d.disk(), d.speed)));
        if let Some(k) = best.map(|p| p.key.clone()) {
            self.select(&k)
        }
    }
    fn record(&mut self, old: &Snapshot, diff: &usb_core::Diff) {
        let timestamp = storage::now();
        let event = |s: &Snapshot, key: &String, change| {
            let d = s.find(key)?.device.as_ref()?;
            Some(storage::Event {
                timestamp,
                change,
                device: d.key(),
                name: d.id.name.clone(),
                port: key.clone(),
                speed: d.speed,
                failed: d.failed(),
            })
        };
        let gone = diff
            .removed
            .iter()
            .filter_map(|k| event(old, k, Change::Disconnected));
        let came = diff
            .added
            .iter()
            .filter_map(|k| event(&self.snap, k, Change::Connected));
        let changed = diff.changed.iter().filter_map(|k| {
            // A new drive letter is not a connection change.
            let (a, b) = (
                event(old, k, Change::Changed)?,
                event(&self.snap, k, Change::Changed)?,
            );
            (a.speed != b.speed || a.failed != b.failed).then_some(b)
        });
        let events: Vec<_> = gone.chain(came).chain(changed).collect();
        if events.is_empty() {
            return;
        }
        if let Some(db) = &self.store
            && let Err(e) = db.record(&events)
        {
            self.trouble(e)
        }
        self.log.splice(0..0, events.into_iter().rev());
        self.log.truncate(4000);
    }
    /// How many times this device dropped out in the last hour, if that is odd.
    fn dropouts(&self, device: &str) -> Option<usize> {
        let since = storage::now().saturating_sub(3_600_000);
        Some(storage::dropouts(&self.log, device, since)).filter(|n| *n >= 3)
    }
    fn announce(&mut self, diff: &usb_core::Diff) {
        let l = self.lang;
        let mut found = None;
        for key in diff.added.iter().chain(&diff.changed) {
            let Some((p, d)) = self
                .snap
                .find(key)
                .and_then(|p| Some((p, p.device.as_ref()?)))
            else {
                continue;
            };
            if !d.id.volumes.is_empty() {
                self.recent = key.clone()
            }
            let advice = self.advice.iter().find(|a| a.subject() == key);
            let toast = |title: String, body: String, test| Toast {
                port: key.clone(),
                title,
                body,
                test,
            };
            if d.failed() && self.settings.notifications {
                let title = match l.0 {
                    true => format!("{} nie działa", d.id.name),
                    false => format!("{} does not work", d.id.name),
                };
                found = Some(toast(title, self.verdict(p, d).body, false));
                break;
            }
            if let Some(tip) = advice.and_then(|a| self.tip(a))
                && self.settings.notifications
            {
                found = Some(toast(tip.title, tip.body, false));
            } else if found.is_none() && !d.id.volumes.is_empty() && self.settings.prompt {
                let title = d.id.name.clone();
                let body = l.t(
                    "Check how fast it really is?",
                    "Sprawdzić, jak szybki jest naprawdę?",
                );
                found = Some(toast(title, body.into(), true));
            }
        }
        if let Some(t) = found
            && self.tray
            && matches!(self.surface, None | Some(Surface::Toast))
            && matches!(self.want, None | Some(Surface::Toast))
            && !self.quit
            && platform::accepts_toast()
        {
            if platform::tell(&t, l.offer(t.test)) {
                return;
            }
            self.toast = Some(t);
            self.opened = Instant::now();
            self.want = Some(Surface::Toast);
        }
    }
    fn receive(&mut self, msg: Msg) {
        let l = self.lang;
        match msg {
            Msg::Scan(c, s) => self.scanned(c, s),
            Msg::Free(all) => {
                let snap = Arc::make_mut(&mut self.snap);
                for (drive, free) in all {
                    snap.set_free(&drive, free)
                }
            }
            Msg::Details(g, k, d) => {
                if g == self.snap.generation {
                    self.details.insert(k, d);
                    self.enrich();
                }
            }
            Msg::Progress(p) => {
                self.bench.samples.extend(p.sample.clone());
                self.bench.progress = Some(p);
            }
            Msg::Finished(result) => {
                self.bench.active = None;
                self.bench.progress = None;
                match result {
                    Ok(record) => {
                        if let Some(db) = &self.store
                            && let Err(e) = db.add(&record)
                        {
                            self.trouble(e)
                        }
                        self.cable_measured(&record);
                        self.history.insert(0, record.clone());
                        self.bench.result = Some(record);
                    }
                    Err(e) => {
                        if let Some(db) = &self.store {
                            db.log(&format!("{e:?}"))
                        }
                        self.cable.running = false;
                        self.bench.error = Some(e);
                    }
                }
                let _ = self.req.send(Request::Refresh);
            }
            Msg::Health(key, answer) => self.health_arrived(key, *answer),
            Msg::Ejected(Eject { name, card, .. }) => self.say(match (l.0, card) {
                (true, true) => format!("{name}: możesz wyjąć kartę."),
                (true, false) => format!("{name}: możesz odłączyć."),
                (false, true) => format!("{name}: you can take the card out."),
                (false, false) => format!("{name} can be unplugged."),
            }),
            Msg::Busy(eject, programs) => {
                let name = &eject.name;
                let mut text = if programs.is_empty() {
                    match l.0 {
                        true => format!("{name} jest w użyciu. Zamknij pliki z tego nośnika."),
                        false => format!("{name} is in use. Close files opened from it."),
                    }
                } else {
                    let what = l.t("cannot be ejected. Close:", "nie da się wysunąć. Zamknij:");
                    format!(
                        "{name}: {what} {}",
                        programs[..programs.len().min(4)].join(", ")
                    )
                };
                if programs.len() > 4 {
                    text += &format!(" +{}", programs.len() - 4)
                }
                let again = l.t("Try again", "Spróbuj ponownie").into();
                self.say(text);
                if let Some(n) = &mut self.notice {
                    n.action = Some((again, Deed::Eject(eject)))
                }
            }
            Msg::Error(e) => self.trouble(e),
            Msg::Do(a) => self.act(a),
            Msg::Answer(port, test) => self.answer(&port, test),
        }
    }
    /// Open the full window, or bring it back from behind others.
    fn open_window(&mut self, page: Page) {
        self.page = page;
        self.want = Some(Surface::Window);
        self.raise = true;
    }
    /// The button of a notification, or a device in the menu.
    fn answer(&mut self, port: &str, test: bool) {
        if test {
            self.open_test(port)
        } else {
            self.select(port);
            self.act(Action::Map)
        }
    }
    fn act(&mut self, a: Action) {
        if self.quit {
            return;
        }
        match a {
            Action::Toggle => {
                // The click that opens the panel again also took its focus away.
                let just = self
                    .closed
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(300));
                if !platform::panels() {
                    self.open_window(self.page)
                } else if self.surface == Some(Surface::Panel) {
                    self.want = None
                } else if !just {
                    self.want = Some(Surface::Panel)
                }
            }
            Action::Map => self.open_window(Page::Map),
            Action::Settings => self.open_window(Page::Settings),
            Action::Test => {
                let key = self.recent.clone();
                self.open_test(&key)
            }
            Action::Quit => self.leave(),
            Action::KeyError => self.say(self.lang.t(
                "Another program already uses this shortcut.",
                "Tego skrótu używa już inny program.",
            )),
        }
    }
    fn leave(&mut self) {
        self.quit = true;
        self.want = None;
        if let Some((_, stop)) = &self.bench.active {
            stop.store(true, Ordering::Relaxed)
        }
    }
    fn present(&self, target: &TestTarget) -> bool {
        self.snap.volumes().iter().any(|(p, d, v)| {
            p.key == target.record.port
                && d.key() == target.record.device
                && v.same_medium(&target.volume)
        })
    }
    fn open_test(&mut self, key: &str) {
        // A confirmation belongs to one drive and one visit.
        self.bench.consent = None;
        if self.bench.active.is_none() {
            let volume = self
                .snap
                .find(key)
                .and_then(|p| p.device.as_ref()?.id.volumes.first().cloned());
            if let Some(v) = volume {
                self.bench.target = v.guid
            }
            self.bench.result = None;
            self.bench.error = None;
        }
        self.bench.mode = Mode::Drive;
        self.open_window(Page::Bench);
    }
    fn can_eject(&self, d: &usb_core::Device) -> bool {
        (!self.replay || self.demo)
            && self.bench.active.is_none()
            && !d.id.instance.is_empty()
            && !d.id.volumes.is_empty()
            && !d.id.volumes.iter().any(|v| v.system)
    }
    /// What to call that on a button.
    fn eject_name(&self, d: &usb_core::Device) -> &'static str {
        if d.slotted() {
            self.lang.t("Eject the card", "Wysuń kartę")
        } else {
            self.lang.t("Eject safely", "Wysuń bezpiecznie")
        }
    }
    fn eject(&mut self, d: &usb_core::Device) {
        if !self.can_eject(d) {
            return;
        }
        let eject = Eject {
            instance: d.id.instance.clone(),
            name: d.id.name.clone(),
            drives: d.id.volumes.iter().map(|v| v.drive.clone()).collect(),
            card: d.slotted(),
        };
        if self.demo {
            let programs = vec!["Word".into(), self.lang.t("Photos", "Zdjęcia").into()];
            self.receive(Msg::Busy(eject, programs));
        } else {
            let _ = self.req.send(Request::Eject(eject));
        }
    }
    fn deed(&mut self, deed: Deed) {
        match deed {
            Deed::Reveal(path) => platform::reveal(&path),
            Deed::Eject(eject) => {
                self.notice = None;
                if !self.demo {
                    let _ = self.req.send(Request::Eject(eject));
                }
            }
        }
    }
    /// Persist settings the UI changed in this frame.
    fn commit(&mut self) {
        if self.saved == self.settings {
            return;
        }
        let old = std::mem::replace(&mut self.saved, self.settings.clone());
        if old.autostart != self.settings.autostart
            && !self.replay
            && !platform::autostart(self.settings.autostart)
        {
            self.settings.autostart = old.autostart;
            self.saved.autostart = old.autostart;
            self.say(self.lang.t(
                "Could not change the startup setting.",
                "Nie udało się zmienić autostartu.",
            ));
        }
        self.lang = Lang(self.settings.polish);
        if self.tray && (old.polish != self.settings.polish || old.hotkey != self.settings.hotkey) {
            platform::configure(&self.settings)
        }
        if let Some(db) = &self.store
            && let Err(e) = db.save(&self.settings)
        {
            self.trouble(e)
        }
    }
    /// Block until a window is wanted. None means the app is done.
    fn next(
        &mut self,
        gpu: &mut Option<platform::Gpu>,
        events: &mut pump::Events,
    ) -> Option<Surface> {
        loop {
            if self.quit && self.bench.active.is_none() {
                return None;
            }
            if let Some(s) = self.want.filter(|_| !self.quit) {
                return Some(s);
            }
            if !self.tray && !self.quit {
                return None;
            }
            if self.parking && !self.quit {
                if let Ok(m) = self.inbox.try_recv() {
                    self.receive(m);
                    continue;
                }
                self.parked = true;
                self.warm = 3;
                return Some(Surface::Panel);
            }
            // Keep the GPU device for a moment so that reopening is instant.
            let msg = match gpu {
                Some(_) => {
                    let since = self.closed.map_or(Duration::MAX, |t| t.elapsed());
                    let left = Duration::from_secs(30).saturating_sub(since);
                    platform::wait(events, &self.inbox, Some(left))
                }
                None => platform::wait(events, &self.inbox, None),
            };
            match msg {
                Ok(m) => self.receive(m),
                Err(RecvTimeoutError::Timeout) => {
                    *gpu = None;
                    platform::trim();
                }
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
    fn attach(&mut self, cc: &eframe::CreationContext<'_>, surface: Surface) {
        theme::fonts(&cc.egui_ctx);
        // A slow computer can need a second between press and release.
        cc.egui_ctx
            .options_mut(|o| o.input_options.max_click_duration = 5.);
        self.engine = cc.wgpu_render_state.as_ref().map(Engine::new);
        self.behind = self
            .engine
            .as_ref()
            .zip(self.place.as_ref().and_then(|p| p.behind.as_ref()))
            .map(|(e, shot)| e.backdrop(None, shot));
        if let Ok(mut w) = self.mail.window.lock() {
            *w = Some(cc.egui_ctx.clone())
        }
        self.needs.borrow_mut().ctx = Some(cc.egui_ctx.clone());
        if self.parked {
            self.effects = platform::effects()
        } else {
            self.reveal = 4;
            self.open(&cc.egui_ctx, surface)
        }
    }
    /// The window is about to be seen.
    fn open(&mut self, ctx: &Context, surface: Surface) {
        self.effects = platform::effects();
        self.surface = Some(surface);
        self.map.pulse = Instant::now();
        self.opened = Instant::now();
        self.focused = false;
        self.frame_ms = 0.;
        if surface == Surface::Panel {
            self.pick()
        }
        if surface != Surface::Toast {
            ctx.send_viewport_cmd(Cmd::Focus)
        }
    }
    /// Learn how long the last frame took, to choose the glass for it. Waiting
    /// for a fast screen is no sign of a slow computer.
    fn took(&mut self, seconds: f32) {
        let work = (seconds - self.rested.as_secs_f32()).max(0.);
        self.frame_ms = self.frame_ms * 0.95 + work * 1000. * 0.05
    }
    /// Wait until it is worth drawing again, see `stride`.
    fn rest(&mut self) {
        let start = Instant::now();
        // The first picture of a panel is never late.
        if !self.parked
            && !platform::covered()
            && let Some(hertz) = platform::hertz()
            && let n @ 2.. = stride(hertz)
        {
            // The screen itself does the rest, half a picture is enough room.
            let gap = Duration::from_secs_f32((n as f32 - 0.5) / hertz as f32);
            std::thread::sleep(gap.saturating_sub(self.drawn.elapsed()));
        }
        self.drawn = Instant::now();
        self.rested = self.drawn - start;
    }
    /// Put the waiting panel next to the tray icon. False if it has to be drawn
    /// in another size first.
    fn unpark(&mut self, ctx: &Context) -> bool {
        let place = platform::place(Surface::Panel);
        let same = platform::unpark();
        self.behind = match (&self.engine, &place.behind) {
            (Some(e), Some(shot)) => Some(e.backdrop(self.behind.take(), shot)),
            _ => None,
        };
        self.place = Some(place);
        self.parked = false;
        self.open(ctx, Surface::Panel);
        self.reveal = ctx.cumulative_frame_nr() + if same { 1 } else { 2 };
        ctx.request_repaint();
        same
    }
    /// Take the panel out of sight, but keep it for the next click.
    fn park(&mut self) {
        platform::park();
        self.leave_view();
        self.parked = true;
    }
    fn leave_view(&mut self) {
        self.live = None;
        self.shone = None;
        self.surface = None;
        self.pinned = false;
        self.bench.consent = None;
        self.gear.close();
        self.closed = Some(Instant::now());
    }
    /// Draw the panel once although nobody sees it.
    fn rehearse(&mut self, ctx: &Context) {
        self.warm -= 1;
        ctx.request_repaint();
        self.dress(ctx);
        let chosen = self.select.clone();
        self.pick();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.panel(ui));
        self.select = chosen;
    }
    fn detach(&mut self) {
        // The settings start the tour again, so closing the window is an answer.
        if self.guided() {
            self.end_tour();
            self.commit()
        }
        if let Ok(mut w) = self.mail.window.lock() {
            *w = None
        }
        self.needs.take();
        self.engine = None;
        self.behind = None;
        self.place = None;
        self.parked = false;
        self.leave_view();
    }
    /// Keep the picture of the desktop under the glass up to date.
    fn follow(&mut self) {
        let through = self.surface != Some(Surface::Window) || self.settings.clarity > 0;
        let on = through && self.finish() != Finish::Flat;
        let pace = match self.surface {
            _ if self.finish() == Finish::Matte => Pace::Calm,
            Some(Surface::Window) => Pace::Window,
            _ => Pace::Panel,
        };
        let want = on.then_some(pace);
        if self.live != want {
            self.live = want;
            platform::live(on, pace, &self.mail);
            if !on && self.surface == Some(Surface::Window) {
                self.behind = None;
                self.shone = None;
            }
        }
        if let Some(shot) = platform::latest().filter(|_| on)
            && let Some(e) = &self.engine
        {
            self.behind = Some(e.backdrop(self.behind.take(), &shot));
            self.shone.get_or_insert_with(Instant::now);
        }
    }
    fn frame(&mut self, ctx: &Context) {
        if platform::covered() {
            // The first picture of a new window was drawn while it was hidden,
            // and others can still wait for the screen.
            if ctx.cumulative_frame_nr() >= self.reveal {
                if let Some(e) = &self.engine {
                    e.finish()
                }
                platform::uncover()
            } else {
                ctx.request_repaint()
            }
        }
        while let Ok(m) = self.inbox.try_recv() {
            if self.parked && matches!(m, Msg::Scan(..)) {
                self.warm = 2
            }
            self.receive(m)
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        // On a graphics device that is gone the window can only be replaced.
        if self.parked && !self.quit && !closing && !platform::lost() {
            if self.want.is_none() {
                if self.warm > 0 {
                    self.rehearse(ctx)
                }
                return;
            }
            if self.want == Some(Surface::Panel) && !self.unpark(ctx) {
                return;
            }
        }
        if closing && !self.parked && self.want == self.surface {
            // Alt+F4 or the title bar button of the system.
            if self.tray {
                self.want = None
            } else {
                self.leave()
            }
        }
        if self.want != self.surface || self.parked {
            let keep = self.surface == Some(Surface::Panel) && self.tray && self.parking;
            if keep && self.want.is_none() && !self.quit && !closing {
                return self.park();
            }
            if self.quit && self.bench.active.is_some() {
                ctx.send_viewport_cmd(Cmd::CancelClose);
                ctx.request_repaint_after(Duration::from_millis(100));
                let text = self.lang.t(
                    "Stopping the test and removing its file…",
                    "Zatrzymuję test i usuwam jego plik…",
                );
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(self.pal.paper))
                    .show(ctx, |ui| {
                        let at = ui.max_rect().center();
                        theme::centered(ui.painter(), at, text, 19.5, true, self.pal.ink)
                    });
            } else {
                ctx.send_viewport_cmd(Cmd::Close);
            }
            return;
        }
        if std::mem::take(&mut self.raise) && self.surface == Some(Surface::Window) {
            ctx.send_viewport_cmd(Cmd::Minimized(false));
            ctx.send_viewport_cmd(Cmd::Focus);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.escape()
        }
        if self.surface == Some(Surface::Panel) {
            let focus = ctx.input(|i| i.focused);
            let settled = self.opened.elapsed() > Duration::from_millis(250);
            if self.focused && !focus && !self.pinned && settled {
                self.want = None;
                ctx.request_repaint();
            }
            self.focused |= focus;
            // Nobody can focus a window before it is on the screen, and some
            // desktops do not do it on their own.
            if cfg!(unix) && !self.focused && self.opened.elapsed() < Duration::from_secs(1) {
                ctx.send_viewport_cmd(Cmd::Focus);
                platform::seize();
                ctx.request_repaint_after(Duration::from_millis(30))
            }
        }
        self.gear_tick(ctx);
        self.follow();
        self.dress(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| match self.surface {
                Some(Surface::Panel) => self.panel(ui),
                Some(Surface::Toast) => self.toast_view(ui),
                _ => self.window(ui),
            });
        self.attend();
        // While a slider is dragged there is nothing worth saving yet.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.commit()
        }
    }
    /// Say which moves of the pointer matter now, see `pump`.
    fn attend(&self) {
        let mut needs = self.needs.borrow_mut();
        let feel = self.testing() && self.gear.feels();
        needs.reports = feel;
        needs.all = feel || self.map.lens && self.page == Page::Map;
        needs.places.clear();
        if self.page == Page::Bench {
            needs.places.extend(self.plot.as_ref().map(|p| p.area))
        }
    }
    /// Light or dark.
    fn dress(&mut self, ctx: &Context) {
        // Glass over a dark desktop is dark, whatever the rest of the system does.
        let over = self.behind.as_ref().map(|b| b.luma);
        let over = over.filter(|_| self.surface != Some(Surface::Window));
        ctx.set_theme(match (&self.settings.theme, over) {
            (Theme::System, Some(luma)) if luma < 0.45 => egui::ThemePreference::Dark,
            (Theme::System, Some(_)) => egui::ThemePreference::Light,
            (Theme::System, None) => match platform::dark() {
                Some(true) => egui::ThemePreference::Dark,
                Some(false) => egui::ThemePreference::Light,
                None => egui::ThemePreference::System,
            },
            (Theme::Dark, _) => egui::ThemePreference::Dark,
            (Theme::Light, _) => egui::ThemePreference::Light,
        });
        let pal = Palette::new(ctx.style().visuals.dark_mode);
        let pal = if self.behind.is_some() {
            pal.on_glass()
        } else {
            pal
        };
        if pal.paper != self.pal.paper
            || pal.clear != self.pal.clear
            || ctx.cumulative_frame_nr() == 0
        {
            theme::apply(ctx, pal)
        }
        self.pal = pal;
    }
    fn escape(&mut self) {
        if self.bench.consent.is_some() {
            self.bench.consent = None
        } else if self.greeting() {
            self.settings.welcomed = true
        } else if self.guided() {
            self.end_tour()
        } else if self.surface != Some(Surface::Window) {
            self.want = None
        } else if self.map.lens || self.map.filters {
            self.map.lens = false;
            self.map.filters = false
        } else if self.search.is_empty() {
            self.select.clear()
        } else {
            self.search.clear()
        }
    }
}
struct View(Rc<RefCell<App>>);
impl eframe::App for View {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        let mut app = self.0.borrow_mut();
        if let Some(s) = frame.info().cpu_usage {
            // Creating the first pipelines says nothing about later frames.
            if ctx.cumulative_frame_nr() > 5 {
                app.took(s)
            }
        }
        app.rest();
        app.frame(ctx);
        if arg("--smoke-ui") {
            if ctx.cumulative_frame_nr() >= 3 {
                app.leave()
            }
            ctx.request_repaint()
        }
    }
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        self.0.borrow_mut().gear_hook(ctx, raw)
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        let app = self.0.borrow();
        if app.floats() {
            return [0.; 4];
        }
        app.pal.paper.to_normalized_gamma_f32()
    }
}
/// The tray icon with a coloured badge, drawn from distances on a grid of 32.
fn icon(level: u8, n: u32) -> egui::IconData {
    let unit = 32. / n as f32;
    let mut rgba = Vec::new();
    let line = |p: (f32, f32), a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy);
        let t = t.clamp(0., 1.);
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    for y in 0..n {
        for x in 0..n {
            let p = ((x as f32 + 0.5) * unit, (y as f32 + 0.5) * unit);
            let q = |c: f32| ((c - 16.).abs() - 8.).max(0.);
            let plate = ((q(p.0).hypot(q(p.1)) - 8.) / unit + 0.5).clamp(0., 1.);
            let mut color = [30., 63., 216.];
            let mut alpha = 1. - plate;
            let mut paint = |d: f32, c: [f32; 3]| {
                let t = (0.5 - d / unit).clamp(0., 1.);
                for (a, b) in color.iter_mut().zip(c) {
                    *a += (b - *a) * t
                }
                alpha = alpha.max(t);
            };
            let white = [255.; 3];
            for (a, b) in [
                ((9., 16.), (22., 16.)),
                ((13., 16.), (17., 9.)),
                ((17., 9.), (22., 9.)),
                ((13., 16.), (17., 23.)),
                ((17., 23.), (22., 23.)),
            ] {
                paint(line(p, a, b) - 1.1, white);
            }
            for c in [(8., 16.), (23.5, 9.), (23.5, 16.), (23.5, 23.)] {
                paint((p.0 - c.0).hypot(p.1 - c.1) - 2.8, white);
            }
            if level > 0 {
                let d = (p.0 - 25.5).hypot(p.1 - 6.5);
                paint(d - 6.4, white);
                let c = if level == 1 {
                    [234., 88., 12.]
                } else {
                    [220., 38., 38.]
                };
                paint(d - 4.9, c);
            }
            rgba.extend(color.map(|v| v as u8));
            rgba.push((alpha * 255.) as u8);
        }
    }
    egui::IconData {
        rgba,
        width: n,
        height: n,
    }
}
fn arg(flag: &str) -> bool {
    std::env::args_os().any(|v| v == flag)
}
fn value(flag: &str) -> Option<std::ffi::OsString> {
    std::env::args_os().skip_while(|a| a != flag).nth(1)
}
fn self_test() -> Result<(), Box<dyn std::error::Error>> {
    let c = if arg("--demo") {
        demo::capture(false)
    } else {
        usb_core::capture()
    };
    let replay = serde_json::from_slice::<Capture>(&serde_json::to_vec(&c)?)?.decode(1);
    if !c.warnings.is_empty() {
        return Err(c.warnings.join(", ").into());
    }
    if arg("--demo") && (replay.volumes().len() != 3 || replay.advice(|_| None).len() != 1) {
        return Err("demo data".into());
    }
    if replay.roots.len() != c.roots.len() + c.native.len() || icon(0, 32).rgba.len() != 4096 {
        return Err("decoder".into());
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    platform::prepare();
    if let Some(what) = value("--health") {
        return health::helper(&what.to_string_lossy());
    }
    if arg("--self-test") {
        return self_test();
    }
    if arg("--record") {
        let p = format!("usbscape-{}.json", storage::now());
        serde_json::to_writer_pretty(std::fs::File::create_new(p)?, &usb_core::capture())?;
        return Ok(());
    }
    let demo = arg("--demo") || arg("--smoke-ui");
    let polish = if arg("--en") {
        false
    } else {
        arg("--pl") || platform::polish()
    };
    let replay = if demo {
        Some(demo::capture(polish))
    } else if let Some(path) = value("--replay") {
        Some(serde_json::from_reader(std::fs::File::open(path)?)?)
    } else {
        None
    };
    if replay.is_none() && !platform::first() {
        return Ok(());
    }
    // Samples and replays never touch the user's own data.
    let store = match replay {
        Some(_) => None,
        None => storage::location()
            .ok()
            .and_then(|path| Store::open(path).ok())
            .map(Arc::new),
    };
    let settings = store
        .as_ref()
        .and_then(|s| s.settings(polish).ok())
        .unwrap_or(Settings {
            polish,
            ..Default::default()
        });
    let events = pump::events()?;
    let (mail, inbox) = Mail::new();
    let req = worker::spawn(mail.clone(), replay.clone());
    let mut app = App::new(settings, store, req, mail, inbox);
    app.replay = replay.is_some();
    app.demo = demo;
    if app.replay {
        app.notice = None;
        app.settings.toured = true;
    }
    app.tray = (!app.replay || arg("--tray")) && platform::start(&app.mail, &app.settings);
    if arg("--background") && app.tray {
        app.want = None
    }
    if arg("--panel") {
        app.want = Some(Surface::Panel)
    }
    if demo {
        if let Ok(m) = app.inbox.recv() {
            app.receive(m)
        }
        demo::furnish(&mut app);
        if let Some(k) = app.snap.volumes().get(1).map(|v| v.0.key.clone()) {
            app.select(&k)
        }
        match value("--effects").as_ref().and_then(|v| v.to_str()) {
            Some("glass") => app.settings.quality = Quality::Glass,
            Some("matte") => app.settings.quality = Quality::Matte,
            Some("flat") => app.settings.quality = Quality::Flat,
            _ => {}
        }
        if arg("--dark") {
            app.settings.theme = Theme::Dark
        }
        if arg("--toast") {
            let tip = app.advice.first().and_then(|a| app.tip(a));
            app.toast = tip.map(|t| Toast {
                port: app.advice[0].subject().into(),
                title: t.title,
                body: t.body,
                test: false,
            });
            app.want = Some(Surface::Toast)
        }
        app.settings.welcomed = !arg("--welcome");
        app.settings.toured = app.settings.welcomed;
        if arg("--news") {
            app.settings.seen = "0.1.0".into()
        }
        app.saved = app.settings.clone();
    }
    let done = run(Rc::new(RefCell::new(app)), events);
    platform::stop();
    done
}
fn run(app: Rc<RefCell<App>>, mut events: pump::Events) -> Result<(), Box<dyn std::error::Error>> {
    let mut gpu = None;
    let mut failed = false;
    let needs = app.borrow().needs.clone();
    loop {
        let Some(surface) = app.borrow_mut().next(&mut gpu, &mut events) else {
            return Ok(());
        };
        let hidden = app.borrow().parked;
        let place = (surface != Surface::Window).then(|| platform::place(surface));
        let mut view = egui::ViewportBuilder::default()
            .with_title("USBscape")
            .with_app_id("USBscape")
            .with_icon(icon(0, 32));
        view = if let Some(p) = &place {
            let view = view
                .with_inner_size(p.size)
                .with_resizable(false)
                .with_decorations(false)
                .with_taskbar(false)
                .with_always_on_top()
                .with_active(surface == Surface::Panel && !hidden);
            platform::popup(view, p)
        } else {
            // Small or strongly scaled screens cannot hold the usual minimum.
            let room = platform::room();
            let size = app.borrow().window_size.unwrap_or(vec2(1360., 850.));
            view.with_inner_size(size.min(room))
                .with_min_inner_size(vec2(960., 620.).min(room))
                .with_clamp_size_to_monitor_size(true)
                .with_decorations(!cfg!(windows))
        };
        let options = eframe::NativeOptions {
            viewport: view,
            renderer: eframe::Renderer::Wgpu,
            centered: place.is_none(),
            wgpu_options: platform::gpu(&mut gpu),
            ..Default::default()
        };
        app.borrow_mut().place = place;
        let shared = app.clone();
        let result = pump::show(
            &mut events,
            options,
            Box::new(move |cc| {
                let mut app = shared.borrow_mut();
                platform::style(cc, surface, hidden);
                app.attach(cc, surface);
                drop(app);
                Ok(Box::new(View(shared)))
            }),
            needs.clone(),
        );
        platform::close();
        let mut app = app.borrow_mut();
        if !hidden && result.is_ok() {
            app.parking = platform::parks()
        } else if app.parked && app.want.is_none() && (result.is_ok() || failed) {
            // Closed by the system or refused twice. Open it on demand instead.
            app.parking = false
        }
        // The window can also be destroyed by the system.
        if result.is_ok() && app.want == app.surface {
            app.want = None;
            if !app.tray {
                app.leave()
            }
        }
        app.detach();
        match result {
            Ok(()) => failed = false,
            // The kept GPU device may be the reason, so try once without it.
            Err(_) if !failed => {
                failed = true;
                gpu = None;
            }
            Err(_) if hidden => {
                failed = false;
                app.parking = false
            }
            // The tray and a running test go on without a window.
            Err(e) if app.tray => {
                failed = false;
                app.want = None;
                app.trouble(e)
            }
            Err(e) => return Err(e.into()),
        }
    }
}
