#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod demo;
mod map;
mod paint;
mod platform;
#[cfg(test)]
mod tests;
mod views;
mod worker;

use disk_bench::{Failure, Profile, Progress, Sample};
use egui::{self, Context, ViewportCommand as Cmd, vec2};
use paint::{Glass, Palette};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use storage::{Label, Record, Settings, Store, Theme};
use usb_core::{Capture, Details, Snapshot, Volume};
use worker::{Event, Request};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
enum Page {
    #[default]
    Map,
    Bench,
    History,
    Settings,
}
#[derive(Clone, Copy, Debug)]
#[cfg_attr(unix, allow(dead_code))]
enum Action {
    Toggle,
    Panel,
    Map,
    Test,
    Settings,
    Quit,
    KeyError,
}
#[derive(Default)]
struct MapState {
    zoom: f32,
    pan: egui::Vec2,
    folded: HashSet<String>,
    empty_hidden: bool,
    internal: bool,
    disks: bool,
    lens: bool,
    case: bool,
    fit: bool,
    old: Option<(Arc<Snapshot>, Instant)>,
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
#[derive(Default)]
struct Bench {
    target: String,
    profile: Profile,
    consent: Option<Consent>,
    active: Option<(TestTarget, Arc<AtomicBool>)>,
    samples: Vec<Sample>,
    progress: Option<Progress>,
    result: Option<Record>,
    error: Option<Failure>,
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
    store: Option<Arc<Store>>,
    labels: BTreeMap<String, Label>,
    history: Vec<Record>,
    lang: Lang,
    pal: Palette,
    shader: Option<Glass>,
    effects: (bool, bool, bool),
    snap: Arc<Snapshot>,
    capture: Option<Arc<Capture>>,
    replay: bool,
    select: String,
    label: String,
    search: String,
    details: BTreeMap<String, Details>,
    more: bool,
    page: Page,
    map: MapState,
    bench: Bench,
    req: Sender<Request>,
    events: Receiver<Event>,
    tx: Sender<Event>,
    actions: Receiver<Action>,
    tray: bool,
    panel: bool,
    pinned: bool,
    hidden: bool,
    quit: bool,
    initial: bool,
    shown: Instant,
    focused: bool,
    message: Option<String>,
    recent: String,
    diag_path: Option<std::path::PathBuf>,
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>, replay: Option<Capture>) -> Self {
        let ctx = &cc.egui_ctx;
        paint::fonts(ctx);
        let store = storage::location()
            .ok()
            .and_then(|dir| Store::open(dir).ok())
            .map(Arc::new);
        let pl = platform::polish();
        let settings = store
            .as_ref()
            .and_then(|s| s.settings(pl).ok())
            .unwrap_or(Settings {
                polish: pl,
                ..Default::default()
            });
        let (actions_tx, actions) = mpsc::channel();
        let tray = replay.is_none() && platform::start(cc, actions_tx, &settings);
        let panel = tray && !arg("--map");
        let (tx, events) = mpsc::channel();
        let req = worker::spawn(ctx.clone(), tx.clone(), replay.clone());
        let mut app = Self::state(settings, store, req, events, tx, actions);
        app.replay = replay.is_some();
        app.shader = cc.wgpu_render_state.as_ref().map(Glass::new);
        app.tray = tray;
        app.panel = panel;
        app.hidden = tray && arg("--background");
        app
    }
    fn state(
        settings: Settings,
        store: Option<Arc<Store>>,
        req: Sender<Request>,
        events: Receiver<Event>,
        tx: Sender<Event>,
        actions: Receiver<Action>,
    ) -> Self {
        let lang = Lang(settings.polish);
        let labels = store
            .as_ref()
            .and_then(|db| db.labels().ok())
            .unwrap_or_default();
        let history = store
            .as_ref()
            .and_then(|db| db.history().ok())
            .unwrap_or_default();
        let message = store.is_none().then(|| {
            lang.t(
                "Local storage unavailable. Changes will last for this session only.",
                "Pamięć lokalna niedostępna. Zmiany tylko na czas sesji.",
            )
            .into()
        });
        Self {
            settings,
            store,
            labels,
            history,
            lang,
            pal: Palette::new(false),
            shader: None,
            effects: platform::effects(),
            snap: Arc::default(),
            capture: None,
            replay: false,
            select: String::new(),
            label: String::new(),
            search: String::new(),
            details: BTreeMap::new(),
            more: false,
            page: Page::Map,
            map: MapState {
                zoom: 1.,
                fit: true,
                ..Default::default()
            },
            bench: Bench::default(),
            req,
            events,
            tx,
            actions,
            tray: false,
            panel: false,
            pinned: false,
            hidden: false,
            quit: false,
            initial: true,
            shown: Instant::now(),
            focused: false,
            message,
            recent: String::new(),
            diag_path: None,
        }
    }
    fn select(&mut self, key: &str) {
        self.select = key.into();
        self.more = self.settings.expert;
        self.label = self
            .labels
            .get(key)
            .map(|l| l.name.clone())
            .unwrap_or_default();
        if let Some(p) = self.snap.find(key)
            && p.device.is_some()
            && !self.replay
            && !self.details.contains_key(key)
        {
            let _ = self
                .req
                .send(Request::Details(self.snap.generation, Box::new(p.clone())));
        }
    }
    fn label_port(&mut self, key: &str, label: Label) {
        if let Some(db) = &self.store
            && let Err(e) = db.label(key, &label)
        {
            self.message = Some(e.to_string())
        }
        self.labels.insert(key.into(), label);
    }
    fn notify(&mut self, ctx: &Context, event: Event) {
        let l = self.lang;
        match event{
            Event::Scan(c,s)=>{
                let diff=s.diff(&self.snap);
                let old=self.snap.generation>0;
                if old && self.effects.0 && self.settings.motion && (!diff.added.is_empty() || !diff.removed.is_empty()){
                    self.map.old=Some((self.snap.clone(),Instant::now()));
                }
                let mut status=0;
                let mut notice=None;
                for p in s.ports(){
                    if let Some(d)=&p.device{
                        let problem=if d.failed(){2}else if d.limited(){1}else{0};
                        status=status.max(problem);
                        if diff.added.contains(&p.key)||diff.changed.contains(&p.key){
                            if !d.id.volumes.is_empty(){self.recent=p.key.clone()}
                            if problem!=0&&self.settings.notifications || d.disk()&&self.settings.prompt{
                                let info=match problem{2=>l.t("Device error","Błąd urządzenia"),1=>l.t("Slower USB connection","Wolniejsze połączenie USB"),_=>l.t("Run a speed test?","Przetestować nośnik?")};
                                notice=Some(format!("{} · {info}",d.id.name));
                            }
                        }
                    }
                }
                if self.tray{platform::status(status,if old{notice.as_deref()}else{None})}
                self.snap=s;self.capture=Some(c);
                for k in diff.added.iter().chain(&diff.removed).chain(&diff.changed){self.details.remove(k);}
                if self.snap.find(&self.select).is_none() || diff.removed.contains(&self.select){self.select.clear()}
                if self.panel && self.select.is_empty(){
                    let k=self.snap.ports().into_iter().filter(|p|p.device.is_some()).max_by_key(|p|p.contains_disk()).map(|p|p.key.clone());
                    if let Some(k)=k{self.select(&k)}
                }
                if !old {self.map.fit=true}
                if let Some((t,stop))=&self.bench.active && !self.present(t){stop.store(true,Ordering::Relaxed)}
                if self.bench.consent.as_ref().is_some_and(|c|!self.present(&c.target)){self.bench.consent=None;self.bench.error=Some(Failure::Changed)}
            }
            Event::Details(g,k,d)=>if g==self.snap.generation{self.details.insert(k,d);},
            Event::Progress(p)=>{if let Some(s)=p.sample.clone(){self.bench.samples.push(s)}self.bench.progress=Some(p);}
            Event::Finished(result)=>{
                self.bench.active=None;
                match result{
                    Ok(report)=>{
                        if let Some(db)=&self.store && let Err(e)=db.add(&report){self.message=Some(e.to_string())}
                        self.history.insert(0,report.clone());self.bench.result=Some(report);
                    }
                    Err(e)=>{if let Some(db)=&self.store{db.log(&format!("{e:?}"))}self.bench.error=Some(e);}
                }
                let _=self.req.send(Request::Refresh);
                if self.quit{ctx.send_viewport_cmd(Cmd::Close)}
            }
            Event::Error(e)=>{if let Some(db)=&self.store{db.log(&e)}self.message=Some(format!("{} · {e}",l.t("The operation failed","Operacja nie powiodła się")));}
            Event::Ejected=>self.message=Some(l.t("Windows or the desktop accepted the eject request. Wait for removal to finish.","System przyjął żądanie wysunięcia. Poczekaj na zakończenie.").into()),
        }
    }
    fn present(&self, target: &TestTarget) -> bool {
        self.snap.volumes().iter().any(|(p, d, v)| {
            p.key == target.record.port
                && d.key() == target.record.device
                && v.same_medium(&target.volume)
        })
    }
    fn open_test(&mut self, ctx: &Context, key: &str) {
        if self.panel {
            self.show(ctx, false)
        }
        if self.bench.active.is_none() {
            if let Some(v) = self
                .snap
                .find(key)
                .and_then(|p| p.device.as_ref())
                .and_then(|d| d.id.volumes.first())
            {
                self.bench.target = v.guid.clone()
            }
            self.bench.result = None;
            self.bench.error = None;
        }
        self.page = Page::Bench;
    }
    fn show(&mut self, ctx: &Context, panel: bool) {
        self.panel = panel;
        self.hidden = false;
        self.shown = Instant::now();
        self.focused = false;
        platform::style(panel);
        ctx.send_viewport_cmd(Cmd::Maximized(false));
        ctx.send_viewport_cmd(Cmd::MinInnerSize(if panel {
            vec2(660., 500.)
        } else {
            vec2(910., 600.)
        }));
        ctx.send_viewport_cmd(Cmd::Resizable(!panel));
        ctx.send_viewport_cmd(Cmd::WindowLevel(if panel {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
        let screen = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(vec2(1440., 900.));
        let size = if panel {
            vec2(760., 600.)
        } else {
            vec2(1320., 810.).min(screen - vec2(48., 88.))
        };
        ctx.send_viewport_cmd(Cmd::InnerSize(size));
        ctx.send_viewport_cmd(Cmd::OuterPosition(if panel {
            platform::anchor(ctx.pixels_per_point())
        } else {
            ((screen - size) * 0.5).to_pos2()
        }));
        ctx.send_viewport_cmd(Cmd::Visible(true));
        ctx.send_viewport_cmd(Cmd::Minimized(false));
        ctx.send_viewport_cmd(Cmd::Focus);
        ctx.request_repaint();
    }
    fn hide(&mut self, ctx: &Context) {
        self.hidden = true;
        ctx.send_viewport_cmd(Cmd::Visible(false))
    }
    fn quit(&mut self, ctx: &Context) {
        self.quit = true;
        if let Some((_, stop)) = &self.bench.active {
            stop.store(true, Ordering::Relaxed)
        } else {
            ctx.send_viewport_cmd(Cmd::Close)
        }
    }
    fn frame(&mut self, ctx: &Context) {
        let prev = self.settings.clone();
        if self.initial {
            self.initial = false;
            if self.hidden {
                self.hide(ctx)
            } else if self.panel {
                self.show(ctx, true)
            }
        }
        while let Ok(a) = self.actions.try_recv() {
            match a {
                Action::Toggle if self.panel && !self.hidden => self.hide(ctx),
                Action::Toggle | Action::Panel => self.show(ctx, true),
                Action::Map | Action::Settings => {
                    self.show(ctx, false);
                    self.page = if matches!(a, Action::Map) {
                        Page::Map
                    } else {
                        Page::Settings
                    };
                }
                Action::Test => {
                    self.show(ctx, false);
                    self.open_test(ctx, &self.recent.clone());
                }
                Action::Quit => self.quit(ctx),
                Action::KeyError => {
                    self.message = Some(
                        self.lang
                            .t("Shortcut is already in use.", "Skrót jest już zajęty.")
                            .into(),
                    )
                }
            }
        }
        while let Ok(e) = self.events.try_recv() {
            self.notify(ctx, e)
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (!self.quit || self.bench.active.is_some())
        {
            if self.tray {
                ctx.send_viewport_cmd(Cmd::CancelClose);
                self.hide(ctx)
            } else if self.bench.active.is_some() {
                ctx.send_viewport_cmd(Cmd::CancelClose);
                self.quit(ctx)
            }
        }
        if self.hidden {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.bench.consent.is_some() {
                self.bench.consent = None
            } else if self.panel {
                self.hide(ctx)
            } else {
                self.select.clear();
                self.search.clear();
                self.map.lens = false;
            }
        }
        if self.panel {
            let focus = ctx.input(|i| i.focused);
            if self.focused
                && !focus
                && !self.pinned
                && self.shown.elapsed() > Duration::from_millis(220)
            {
                self.hide(ctx);
                return;
            }
            self.focused |= focus;
        }
        ctx.set_theme(match self.settings.theme {
            Theme::System => egui::ThemePreference::System,
            Theme::Dark => egui::ThemePreference::Dark,
            Theme::Light => egui::ThemePreference::Light,
        });
        self.pal = Palette::new(ctx.style().visuals.dark_mode);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                if self.panel {
                    self.flyout(ui)
                } else {
                    self.window(ui)
                }
            });
        self.dialogs(ctx);
        if prev != self.settings {
            if prev.autostart != self.settings.autostart
                && !platform::autostart(self.settings.autostart)
            {
                self.settings.autostart = prev.autostart;
                self.message = Some(
                    self.lang
                        .t(
                            "Could not change startup settings.",
                            "Nie można zmienić autostartu.",
                        )
                        .into(),
                );
            }
            self.lang = Lang(self.settings.polish);
            if self.tray
                && (prev.polish != self.settings.polish || prev.hotkey != self.settings.hotkey)
            {
                platform::configure(&self.settings)
            }
            if let Some(db) = &self.store
                && let Err(e) = db.save(&self.settings)
            {
                self.message = Some(e.to_string())
            }
            ctx.request_repaint();
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.frame(ctx);
        if self.replay && arg("--smoke-ui") {
            if ctx.cumulative_frame_nr() >= 3 {
                self.quit(ctx)
            } else {
                ctx.request_repaint()
            }
        }
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
}
fn icon(level: u8) -> egui::IconData {
    let mut rgba = Vec::new();
    for y in 0i32..32 {
        for x in 0i32..32 {
            let dist = |a: i32, b: i32| (x - a).pow(2) + (y - b).pow(2);
            let mut pixel = if dist(16, 16) < 238 {
                [36, 77, 245, 255]
            } else {
                [0; 4]
            };
            if [(7, 16), (22, 8), (22, 16), (22, 24)]
                .iter()
                .any(|&(a, b)| dist(a, b) < 10)
                || (8..=21).contains(&x)
                    && ((16 - y).abs() <= 1 || (x >= 12 && ((16 - y).abs() - (x - 12)).abs() <= 1))
            {
                pixel = [255; 4]
            }
            if dist(26, 26) < 27 {
                pixel = match level {
                    1 => [255, 139, 23, 255],
                    2 => [243, 60, 54, 255],
                    _ => [35, 211, 113, 255],
                }
            }
            rgba.extend(pixel);
        }
    }
    egui::IconData {
        rgba,
        width: 32,
        height: 32,
    }
}
fn arg(flag: &str) -> bool {
    std::env::args_os().any(|v| v == flag)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if arg("--self-test") {
        let c = if arg("--demo") {
            demo::capture()
        } else {
            usb_core::capture()
        };
        let b = serde_json::to_vec(&c)?;
        let replay = serde_json::from_slice::<Capture>(&b)?.decode(1);
        if !c.warnings.is_empty() {
            return Err(c.warnings.join(", ").into());
        }
        if arg("--demo") {
            assert_eq!(replay.volumes().len(), 2);
            assert!(
                replay
                    .ports()
                    .iter()
                    .any(|p| p.device.as_ref().is_some_and(|d| d.limited()))
            );
        }
        assert_eq!(replay.roots.len(), c.roots.len() + c.native.len());
        assert_eq!(icon(0).rgba.len(), 4096);
        return Ok(());
    }
    if arg("--record") {
        let p = format!("usbscape-{}.json", storage::now());
        serde_json::to_writer_pretty(std::fs::File::create_new(p)?, &usb_core::capture())?;
        return Ok(());
    }
    let replay = if arg("--demo") || arg("--smoke-ui") {
        Some(demo::capture())
    } else if let Some(path) = std::env::args_os().skip_while(|a| a != "--replay").nth(1) {
        Some(serde_json::from_reader(std::fs::File::open(path)?)?)
    } else {
        None
    };
    if replay.is_none() && !platform::first() {
        return Ok(());
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title("USBscape")
        .with_app_id("USBscape")
        .with_icon(icon(0))
        .with_transparent(cfg!(windows))
        .with_decorations(!cfg!(windows))
        .with_inner_size([1280., 800.])
        .with_min_inner_size([910., 600.]);
    let opts = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "USBscape",
        opts,
        Box::new(move |cc| Ok(Box::new(App::new(cc, replay)))),
    )?;
    Ok(())
}
