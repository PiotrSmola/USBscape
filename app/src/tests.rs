//! Drives the real UI without a window: controls are found by the names that
//! screen readers get, then clicked with pointer events.
use super::*;
use crate::{export::*, glass::paint_to};
use egui::{Color32, Event, PointerButton, RawInput, accesskit, pos2};
use egui_wgpu::RenderState;
use usb_core::Cause;

struct Rig {
    app: App,
    ctx: Context,
    size: Vec2,
    scale: f32,
    time: f64,
    nodes: Vec<(String, Rect)>,
    state: Option<RenderState>,
    shapes: Vec<egui::epaint::ClippedShape>,
    /// Where the window is on the screen.
    at: Pos2,
}
impl Rig {
    fn new(pl: bool, size: Vec2) -> Self {
        let ctx = Context::default();
        theme::fonts(&ctx);
        ctx.enable_accesskit();
        let settings = Settings {
            polish: pl,
            theme: Theme::Light,
            welcomed: true,
            toured: true,
            seen: tour::VERSION.into(),
            ..Default::default()
        };
        let (mail, inbox) = Mail::new();
        let mut app = App::new(settings, None, mpsc::channel().0, mail, inbox);
        app.replay = true;
        app.demo = true;
        let c = demo::capture(pl);
        app.receive(Msg::Scan(Arc::new(c.clone()), Arc::new(c.decode(1))));
        demo::furnish(&mut app);
        let key = app.snap.volumes().get(1).unwrap().0.key.clone();
        app.select(&key);
        app.saved = app.settings.clone();
        app.surface = app.want;
        let shapes = vec![];
        let mut rig = Self {
            app,
            ctx,
            size,
            scale: 1.,
            time: 0.,
            nodes: vec![],
            state: None,
            shapes,
            at: Pos2::ZERO,
        };
        rig.frames(4, vec![]);
        rig
    }
    /// From here on with real glass.
    fn light(&mut self, state: &RenderState) {
        self.frames(2, vec![]);
        // The atlas was already handed out during the first frames.
        let atlas = self.ctx.fonts(|f| f.image());
        let full = egui::epaint::ImageDelta::full(
            egui::ImageData::Color(atlas.into()),
            egui::TextureOptions::LINEAR,
        );
        let id = egui::TextureId::default();
        state
            .renderer
            .write()
            .update_texture(&state.device, &state.queue, id, &full);
        art::forget(&self.ctx);
        self.state = Some(state.clone());
        self.app.engine = Some(Engine::new(state));
        self.app.settings.quality = Quality::Glass;
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1. / 30.;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let view = input.viewports.entry(input.viewport_id).or_default();
        view.native_pixels_per_point = Some(self.scale);
        view.inner_rect = Some(Rect::from_min_size(self.at, self.size));
        self.app.gear_hook(&self.ctx, &mut input);
        let out = self.ctx.run(input, |ctx| self.app.frame(ctx));
        if let Some(s) = &self.state {
            let mut r = s.renderer.write();
            for (id, delta) in &out.textures_delta.set {
                r.update_texture(&s.device, &s.queue, *id, delta)
            }
        }
        self.shapes = out.shapes;
        if let Some(update) = out.platform_output.accesskit_update {
            let bounds = |n: &accesskit::Node| {
                let b = n.bounds()?;
                let v = |v: f64| v as f32;
                Some(Rect::from_min_max(
                    pos2(v(b.x0), v(b.y0)),
                    pos2(v(b.x1), v(b.y1)),
                ))
            };
            self.nodes = update
                .nodes
                .iter()
                .filter_map(|(_, n)| Some((n.label().or(n.value())?.to_owned(), bounds(n)?)))
                .collect();
        }
    }
    fn frames(&mut self, n: usize, events: Vec<Event>) {
        self.frame(events);
        for _ in 1..n {
            self.frame(vec![])
        }
    }
    fn find(&self, name: &str) -> Option<Rect> {
        let all = || self.nodes.iter();
        all()
            .find(|n| n.0 == name)
            .or_else(|| all().find(|n| n.0.starts_with(name)))
            .map(|n| n.1)
    }
    fn click(&mut self, name: &str) {
        let Some(r) = self.find(name) else {
            let names: Vec<_> = self.nodes.iter().map(|n| &n.0).collect();
            panic!("no control named {name:?} in {names:?}")
        };
        self.click_at(r.center());
    }
    fn say(&mut self, en: &str, pl: &str) {
        let name = self.app.lang.t(en, pl).to_owned();
        self.click(&name)
    }
    fn click_at(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        self.frames(2, vec![]);
    }
    fn key(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            }]);
        }
    }
    /// Let animations end and background messages arrive.
    fn settle(&mut self) {
        self.frames(70, vec![]);
    }
}

#[test]
fn every_page_fits_and_answers_in_both_languages() {
    for pl in [false, true] {
        for size in [vec2(960., 620.), vec2(1440., 900.)] {
            let mut rig = Rig::new(pl, size);
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for name in if pl {
                ["Testy", "Historia", "Ustawienia", "Mapa"]
            } else {
                ["Tests", "History", "Settings", "Map"]
            } {
                rig.click(name);
                rig.settle();
                assert!(rig.shapes.len() > 60, "{name}");
                // The toolbar never leaves the window.
                for tab in rig.nodes.iter().filter(|n| n.0 == name) {
                    assert!(screen.contains_rect(tab.1), "{name} {tab:?}");
                }
            }
            assert!(rig.app.bench.active.is_none());
        }
    }
}
#[test]
fn a_test_needs_consent_and_then_shows_a_verdict() {
    let mut rig = Rig::new(true, vec2(1440., 900.));
    rig.click("Testuj prędkość");
    assert_eq!(rig.app.page, Page::Bench);
    rig.click("Testuj ponownie");
    assert!(rig.app.bench.consent.is_some());
    // The button is inert until the drive is confirmed.
    rig.click("Rozpocznij test");
    assert!(rig.app.bench.active.is_none() && rig.app.bench.consent.is_some());
    // Controls under the sheet do not react.
    rig.click("Historia");
    assert_eq!(rig.app.page, Page::Bench);
    rig.click("To jest właściwy nośnik");
    rig.click("Rozpocznij test");
    assert!(rig.app.bench.active.is_some());
    let end = Instant::now() + Duration::from_secs(60);
    while rig.app.bench.active.is_some() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
        rig.frame(vec![]);
    }
    assert!(rig.app.bench.result.is_some(), "{:?}", rig.app.bench.error);
    rig.settle();
    assert!(rig.find("Zapisz jako CSV").is_some());
}
#[test]
fn a_confirmation_never_carries_over_to_another_visit() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.click("Test speed");
    rig.click("Test again");
    rig.click("This is the right drive");
    assert!(rig.app.bench.consent.as_ref().unwrap().checked);
    let other = rig.app.snap.volumes()[0].0.key.clone();
    rig.app.open_test(&other);
    assert!(rig.app.bench.consent.is_none());
    rig.settle();
    rig.click("Test again");
    assert!(rig.app.bench.consent.is_some());
    rig.app.detach();
    assert!(rig.app.bench.consent.is_none());
}
#[test]
fn free_space_follows_the_drive() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    let drive = rig.app.snap.volumes()[0].2.clone();
    let other = rig.app.snap.volumes()[1].2.free;
    rig.app
        .receive(Msg::Free(vec![(drive.drive.clone(), 1234)]));
    let all = rig.app.snap.volumes();
    assert_eq!((all[0].2.free, all[1].2.free), (1234, other));
    let mut id = all[0].1.id.clone();
    assert_eq!(id.space(), Some([1234, drive.total]));
    // Two volumes in one container share their space.
    id.volumes.push(id.volumes[0].clone());
    assert_eq!(id.space(), Some([1234, drive.total]));
    id.volumes[1].free = 10;
    assert_eq!(id.space(), Some([1244, 2 * drive.total]));
    id.volumes.clear();
    assert_eq!(id.space(), None);
}
#[test]
fn search_keeps_the_focus_while_the_page_changes() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.click("Tests");
    rig.settle();
    // Inside the field on every system. Windows has window buttons beside it.
    rig.click_at(pos2(1230., 32.));
    for c in ["s", "s", "d"] {
        rig.frame(vec![Event::Text(c.into())]);
        rig.frame(vec![]);
    }
    assert_eq!((rig.app.search.as_str(), rig.app.page), ("ssd", Page::Map));
}
#[test]
fn quitting_waits_for_the_test_and_ignores_other_wishes() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    let stop = Arc::new(AtomicBool::new(false));
    rig.app.bench.active = Some((TestTarget::default(), stop.clone()));
    rig.app.act(Action::Quit);
    assert!(stop.load(Ordering::Relaxed));
    rig.app.act(Action::Map);
    assert_eq!(rig.app.want, None);
    rig.frame(vec![]);
    rig.frame(vec![]);
    assert!(!rig.shapes.is_empty());
}
#[test]
fn first_start_asks_for_transparency_once() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.app.settings.quality = Quality::Matte;
    rig.app.settings.welcomed = false;
    rig.frames(3, vec![]);
    let r = rig.find("Transparency").unwrap();
    rig.click_at(pos2(r.left() + 2., r.center().y));
    assert_eq!(rig.app.settings.clarity, 0);
    rig.click_at(pos2(r.right() - 2., r.center().y));
    assert_eq!(rig.app.settings.clarity, 100);
    rig.key(egui::Key::ArrowLeft);
    // Nothing behind the sheet reacts.
    rig.click("Settings");
    assert_eq!(rig.app.page, Page::Map);
    rig.click("Done");
    assert!(rig.app.saved.welcomed && rig.app.saved.clarity >= 95);
    rig.click("Settings");
    rig.settle();
    assert!(rig.find("Transparency").is_some() && rig.find("Done").is_none());
}
#[test]
fn first_start_continues_with_the_tour_and_returns() {
    for pl in [false, true] {
        let mut rig = Rig::new(pl, vec2(960., 620.));
        let chosen = rig.app.select.clone();
        rig.app.settings.quality = Quality::Matte;
        rig.app.settings.welcomed = false;
        rig.app.settings.toured = false;
        rig.frames(3, vec![]);
        assert!(rig.app.tour.is_none());
        rig.say("Done", "Gotowe");
        let mut pages = vec![rig.app.page];
        while rig.find(rig.app.lang.t("Next", "Dalej")).is_some() {
            rig.settle();
            // What lies under the bubble stays still.
            let page = rig.app.page;
            rig.say("Map", "Mapa");
            assert_eq!(rig.app.page, page);
            rig.say("Next", "Dalej");
            pages.push(rig.app.page);
        }
        for page in [Page::Bench, Page::History, Page::Settings] {
            assert!(pages.contains(&page), "{page:?}");
        }
        rig.key(egui::Key::ArrowLeft);
        assert!(rig.find(rig.app.lang.t("Next", "Dalej")).is_some());
        assert!(!rig.app.saved.toured);
        rig.key(egui::Key::ArrowRight);
        rig.frame(vec![]);
        rig.say("Done", "Gotowe");
        assert!(rig.app.saved.toured && !rig.app.guided());
        assert_eq!((rig.app.page, &rig.app.select), (Page::Map, &chosen));
    }
}
#[test]
fn an_update_shows_the_news_once_and_never_during_a_task() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.app.settings.seen = "0.1.0".into();
    rig.app.page = Page::Bench;
    rig.frames(3, vec![]);
    assert!(rig.app.news.is_none());
    rig.click("Map");
    rig.frames(3, vec![]);
    rig.click("Show me");
    assert!(rig.app.tour.is_some() && rig.app.news.is_none());
    rig.key(egui::Key::Escape);
    rig.frames(3, vec![]);
    assert!(!rig.app.guided());
    assert_eq!(rig.app.saved.seen, tour::VERSION);
    // Both can be called back.
    rig.click("Settings");
    rig.settle();
    rig.app.all_news();
    rig.frames(3, vec![]);
    rig.click("Got it");
    rig.app.start_tour();
    rig.frames(3, vec![]);
    rig.click("Skip");
    assert_eq!((rig.app.guided(), rig.app.page), (false, Page::Settings));
}
#[test]
fn closing_the_window_ends_the_tour_for_good() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.app.settings.toured = false;
    rig.frames(3, vec![]);
    assert!(rig.app.tour.is_some());
    rig.app.detach();
    assert!(rig.app.saved.toured && rig.app.tour.is_none());
}
#[test]
fn every_kind_has_a_name_and_a_card_can_leave_alone() {
    use usb_core::Kind::*;
    let mut rig = Rig::new(true, vec2(1440., 900.));
    let c = demo::gallery(false);
    let snap = Arc::new(c.decode(2));
    let kinds: Vec<_> = snap.ports()[..14]
        .iter()
        .map(|p| p.device.as_ref().unwrap().kind())
        .collect();
    let all = [
        Wifi, SoundCard, Speaker, Instrument, Capture, Scanner, Tablet, Display, Key, Lights,
        Reader, Bluetooth, Microphone, Printer,
    ];
    assert_eq!(kinds, all);
    let names: std::collections::HashSet<_> = all.iter().map(|k| rig.app.lang.kind(*k)).collect();
    assert_eq!(names.len(), all.len());
    // The card of the demo sits in a slot, and only the card is let go.
    let card = rig
        .app
        .snap
        .find("cards#1")
        .unwrap()
        .device
        .clone()
        .unwrap();
    assert!(card.slotted() && rig.app.can_eject(&card));
    let tip = rig
        .app
        .verdict(rig.app.snap.find("cards#1").unwrap(), &card);
    assert_eq!(tip.title, "Karta jest gotowa.");
    rig.app.receive(Msg::Scan(Arc::new(c), snap));
    rig.app.select("PCI2#USB(11)");
    rig.frames(3, vec![]);
    let port = rig.app.snap.find("PCI2#USB(11)").unwrap();
    let tip = rig.app.verdict(port, port.device.as_ref().unwrap());
    assert_eq!(tip.title, "Brak karty.");
}
/// Open the condition of a drive, with a made up answer.
fn health(rig: &mut Rig, drive: usize, answer: Option<health::Answer>) {
    let answer = answer.unwrap_or_else(|| demo::health(10, true));
    let snap = rig.app.snap.clone();
    let port = &snap.volumes()[drive].0.key;
    rig.app.open_health(port);
    let key = rig.app.health_key();
    rig.app.receive(Msg::Health(key, Box::new(answer)));
    rig.settle();
}
#[test]
fn a_disk_tells_how_it_is_doing() {
    let mut rig = Rig::new(true, vec2(1440., 900.));
    let snap = rig.app.snap.clone();
    let [stick, ssd] = [0, 1].map(|i| snap.volumes()[i].0.clone());
    assert_eq!(rig.app.health_note(&ssd).unwrap().0, "Sprawdź");
    health(&mut rig, 1, Some(Err(Cause::Rights)));
    assert!(rig.find("Odczytaj stan").is_some());
    health(&mut rig, 1, None);
    assert!(rig.find("Odczytaj ponownie").is_some());
    assert_eq!(rig.app.health_note(&ssd).unwrap().0, "dobry, 97%");
    // Saying no later keeps what is known.
    health(&mut rig, 1, Some(Err(Cause::Refused)));
    assert_eq!(rig.app.health_note(&ssd).unwrap().0, "dobry, 97%");
    health(&mut rig, 1, Some(Ok(demo::worn())));
    assert_eq!(rig.app.health_note(&ssd).unwrap().0, "wymaga uwagi");
    // A stick keeps no record, but there is another test for it.
    health(&mut rig, 0, Some(Err(Cause::Stick)));
    assert!(rig.app.health_note(&stick).is_none());
    rig.click("Zbadaj prawdziwą pojemność");
    assert!(rig.app.bench.mode == Mode::Drive);
    assert_eq!(rig.app.bench.profile, Profile::Capacity);
    assert_eq!(
        rig.app.bench.target,
        stick.device.unwrap().id.volumes[0].guid
    );
}
#[test]
fn escape_closes_one_thing_at_a_time() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.click("Test speed");
    rig.click("Test again");
    assert!(rig.app.bench.consent.is_some());
    rig.key(egui::Key::Escape);
    assert!(rig.app.bench.consent.is_none() && !rig.app.select.is_empty());
    rig.key(egui::Key::Escape);
    assert!(rig.app.select.is_empty());
}
#[test]
fn assistant_leads_to_the_device_and_language_changes_at_once() {
    let mut rig = Rig::new(true, vec2(1440., 900.));
    rig.app.select.clear();
    rig.settle();
    assert_eq!(rig.app.advice.len(), 1);
    let title = rig.app.tip(&rig.app.advice[0].clone()).unwrap().title;
    rig.click(&title);
    assert_eq!(rig.app.select, rig.app.advice[0].subject());
    rig.click("Szczegóły");
    assert!(rig.app.technical);
    rig.click("Ustawienia");
    rig.click("English");
    rig.settle();
    assert!(rig.find("Tests").is_some());
}
#[test]
fn panel_and_toast_open_the_window() {
    for (surface, name, page) in [
        (Surface::Panel, "Testuj prędkość", Page::Bench),
        (Surface::Panel, "Pokaż port", Page::Map),
        (Surface::Panel, "Ustawienia", Page::Settings),
        (Surface::Toast, "Pokaż na mapie", Page::Map),
    ] {
        let place = Place {
            size: vec2(768., 684.),
            pane: Rect::from_min_size(
                pos2(24., 24.),
                Vec2::from(if surface == Surface::Panel {
                    PANEL
                } else {
                    TOAST
                }),
            ),
            icon: None,
            corner: None,
            scale: 1.,
            behind: None,
        };
        let mut rig = Rig::new(true, place.size);
        rig.app.place = Some(place);
        rig.app.want = Some(surface);
        rig.app.surface = Some(surface);
        rig.app.opened = Instant::now();
        rig.app.toast = Some(Toast {
            port: rig.app.advice[0].subject().into(),
            title: "SSD".into(),
            body: "…".into(),
            test: false,
        });
        rig.settle();
        rig.click(name);
        assert_eq!(
            (rig.app.want, rig.app.page),
            (Some(Surface::Window), page),
            "{name}"
        );
    }
}
#[test]
fn a_replay_never_touches_a_drive() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    rig.app.demo = false;
    let d = rig.app.snap.volumes()[0].1.clone();
    assert!(!rig.app.can_eject(&d));
    rig.click("Tests");
    rig.settle();
    assert!(rig.find("Start test").is_none() && rig.find("Test again").is_none());
}
#[test]
fn peripherals_have_their_own_tests() {
    for pl in [false, true] {
        for size in [vec2(960., 620.), vec2(1440., 900.)] {
            for view in 0..6 {
                let mut rig = Rig::new(pl, size);
                gear_at(&mut rig, view);
                rig.settle();
                assert!(rig.shapes.len() > 60, "{view}");
                assert!(rig.app.testing());
                rig.app.page = Page::Map;
                rig.frame(vec![]);
                // Nothing goes on listening on another page.
                assert!(rig.app.gear.sound.is_none());
                assert_eq!(rig.app.gear.input.pace.total, 0);
            }
        }
    }
}
#[test]
fn the_mouse_test_counts_what_the_window_gets() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    let port = rig.app.snap.ports().iter().find_map(|p| {
        let kind = p.device.as_ref()?.kind();
        (kind == usb_core::Kind::Mouse).then(|| p.key.clone())
    });
    rig.app.select(&port.unwrap());
    rig.settle();
    rig.click("Test this device");
    rig.frames(3, vec![]);
    assert!(rig.app.testing() && rig.app.gear.test == gear::Test::Mouse);
    for _ in 0..8 {
        let moves = vec![Event::MouseMoved(vec2(3., 1.)); 8];
        rig.frame(moves);
        std::thread::sleep(Duration::from_millis(8));
    }
    assert_eq!(rig.app.gear.input.pace.total, 64);
    rig.click("Start over");
    assert_eq!(rig.app.gear.input.pace.total, 0);
    rig.click("Clicks");
    rig.click("Click here");
    rig.click("Click here");
    let b = &rig.app.gear.input.clicks.buttons[0];
    assert_eq!((b.clicks, b.down), (2, false));
}
#[test]
fn keys_under_test_do_not_steer_the_program() {
    let mut rig = Rig::new(true, vec2(1440., 900.));
    rig.app.page = Page::Bench;
    rig.frames(2, vec![]);
    rig.click("Peryferia");
    rig.click("Klawiatura");
    let chosen = rig.app.select.clone();
    rig.key(egui::Key::Escape);
    rig.key(egui::Key::A);
    assert_eq!(rig.app.select, chosen);
    assert!(rig.app.search.is_empty());
    let seen = &rig.app.gear.input.keys.seen;
    assert!(seen.contains(&1) && seen.contains(&0x1e));
    // Holding Escape leads out.
    rig.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }]);
    rig.app.gear.input.keys.escape = Instant::now().checked_sub(Duration::from_secs(2));
    rig.frames(2, vec![]);
    assert!(!rig.app.testing());
}
#[test]
fn two_ports_can_be_joined_and_split() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    let keys = |r: &Rig| {
        let all = r.app.snap.ports();
        all.iter().map(|p| p.key.clone()).collect::<Vec<_>>()
    };
    let before = keys(&rig);
    // A free fast port, and the slow one that the mouse is in.
    rig.app.select("PCI1#USB(5)");
    rig.settle();
    rig.click("Join with another port");
    rig.settle();
    // The same name is on the map, further left.
    let row = rig.nodes.iter().filter(|n| n.0 == "Port 1, back");
    let row = row.max_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    rig.click_at(row.unwrap().1.center());
    rig.settle();
    assert_eq!(rig.app.select, "PCI1#USB(1)");
    assert!(!keys(&rig).contains(&"PCI1#USB(5)".to_owned()));
    let port = rig.app.snap.find("PCI1#USB(1)").unwrap();
    assert!(port.usb3 && port.device.is_some() && port.companion == Some(5));
    // It lasts over scans and is not an event.
    let events = rig.app.log.len();
    let c = rig.app.capture.clone().unwrap();
    let snap = Arc::new(c.decode(7));
    rig.app.receive(Msg::Scan(c, snap));
    assert_eq!(
        (rig.app.log.len(), keys(&rig).len()),
        (events, before.len() - 1)
    );
    rig.settle();
    rig.click("Split");
    rig.settle();
    assert_eq!(keys(&rig), before);
}
#[test]
fn removing_target_cancels_pending_consent() {
    let mut rig = Rig::new(false, vec2(1440., 900.));
    let a = &mut rig.app;
    let snap = a.snap.clone();
    let (p, d, v) = snap.volumes()[0];
    let target = TestTarget {
        volume: v.clone(),
        record: Record {
            device: d.key(),
            port: p.key.clone(),
            ..Default::default()
        },
    };
    assert!(a.present(&target));
    a.bench.consent = Some(Consent {
        target,
        bytes: 1,
        typed: String::new(),
        checked: false,
    });
    a.receive(Msg::Scan(Arc::default(), Arc::default()));
    assert!(a.bench.consent.is_none());
    assert_eq!(a.bench.error, Some(Failure::Changed));
}

#[test]
fn fast_screens_do_not_cost_more() {
    let rate = |hertz: u32| hertz / stride(hertz);
    assert_eq!([59, 60, 75, 90].map(rate), [59, 60, 75, 90]);
    assert_eq!([120, 144, 165, 240, 360].map(rate), [60, 72, 55, 60, 72]);
}

#[test]
fn waiting_for_a_fast_screen_is_not_slowness() {
    let mut app = Rig::new(false, vec2(900., 600.)).app;
    app.rested = Duration::from_millis(12);
    (0..200).for_each(|_| app.took(0.014));
    assert!((1.9..2.1).contains(&app.frame_ms), "{}", app.frame_ms);
    app.rested = Duration::ZERO;
    (0..200).for_each(|_| app.took(0.014));
    assert!(app.frame_ms > 13.);
}

// Set USBSCAPE_RENDER_DIR to a scratch directory to see every page as PNG.
#[test]
#[ignore = "requires a wgpu adapter and USBSCAPE_RENDER_DIR"]
fn render_every_view() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("USBSCAPE_RENDER_DIR").expect("set USBSCAPE_RENDER_DIR"),
    );
    // For the pictures in the README: another language and more pixels.
    let pl = std::env::var("USBSCAPE_RENDER_LANG").as_deref() != Ok("en");
    let scale = std::env::var("USBSCAPE_RENDER_SCALE").map_or(1., |v| v.parse().unwrap());
    let only = std::env::var("USBSCAPE_RENDER_ONLY").unwrap_or_default();
    let instance = wgpu::Instance::default();
    let config = Default::default();
    let base = pollster::block_on(RenderState::create(
        &config, &instance, None, None, 1, false,
    ));
    let base = base.unwrap();
    type Prepare = fn(&mut Rig);
    let views: [(&str, Vec2, Prepare); 45] = [
        ("map", vec2(1440., 900.), |_| {}),
        ("map-slow", vec2(1440., 900.), |r| {
            let slow = r.app.advice[0].subject().to_owned();
            r.app.select(&slow)
        }),
        ("map-thunderbolt", vec2(1440., 1000.), |r| {
            let c = demo::thunderbolt(r.app.settings.polish);
            let snap = Arc::new(c.decode(2));
            r.app.receive(Msg::Scan(Arc::new(c), snap));
            r.app.select("thunderbolt/0-0#1");
            r.frames(6, vec![]);
        }),
        ("map-kinds", vec2(1440., 1100.), |r| {
            let c = demo::gallery(r.app.settings.polish);
            let snap = Arc::new(c.decode(2));
            r.app.receive(Msg::Scan(Arc::new(c), snap));
            r.app.select("PCI2#USB(11)");
            r.app.map.fit = true;
            r.frames(6, vec![]);
        }),
        ("map-card", vec2(1440., 900.), |r| r.app.select("cards#1")),
        ("map-wide", vec2(1920., 1040.), |_| {}),
        ("map-assistant", vec2(1440., 900.), |r| r.app.select.clear()),
        ("welcome", vec2(1200., 800.), |r| {
            r.app.settings.welcomed = false
        }),
        ("map-small", vec2(960., 620.), |_| {}),
        ("news", vec2(1200., 800.), |r| {
            r.app.settings.seen = "0.1.0".into()
        }),
        ("news-small", vec2(960., 620.), |r| r.app.all_news()),
        ("news-short", vec2(1200., 800.), |r| {
            r.app.settings.seen = "0.3.0".into()
        }),
        ("tour-1", vec2(1440., 900.), |r| r.app.start_tour()),
        ("tour-2", vec2(1440., 900.), |r| tour_at(r, 1)),
        ("tour-3", vec2(1440., 900.), |r| tour_at(r, 2)),
        ("tour-4", vec2(1440., 900.), |r| tour_at(r, 3)),
        ("tour-6", vec2(1440., 900.), |r| tour_at(r, 5)),
        ("tour-small", vec2(960., 620.), |r| r.app.start_tour()),
        ("tour-small-2", vec2(960., 620.), |r| tour_at(r, 1)),
        ("map-dark", vec2(1440., 900.), |r| {
            r.app.settings.theme = Theme::Dark
        }),
        ("map-lens", vec2(1440., 900.), |r| {
            r.app.map.lens = true;
            r.frame(vec![Event::PointerMoved(pos2(560., 420.))]);
        }),
        ("technical", vec2(1440., 900.), |r| r.app.technical = true),
        ("bench", vec2(1440., 900.), |r| {
            r.say("Test speed", "Testuj prędkość")
        }),
        ("bench-small", vec2(1024., 768.), |r| {
            let slow = r.app.advice[0].subject().to_owned();
            r.app.select(&slow);
            r.frames(3, vec![]);
            r.say("Test speed", "Testuj prędkość")
        }),
        ("consent", vec2(1440., 900.), |r| {
            r.app.page = Page::Bench;
            r.settle();
            r.say("Test again", "Testuj ponownie");
        }),
        ("health", vec2(1440., 1040.), |r| health(r, 1, None)),
        ("health-worn", vec2(1440., 1040.), |r| {
            health(r, 1, Some(Ok(demo::worn())))
        }),
        ("health-ask", vec2(1440., 900.), |r| {
            health(r, 1, Some(Err(Cause::Rights)))
        }),
        ("health-stick", vec2(1440., 900.), |r| {
            health(r, 0, Some(Err(Cause::Stick)))
        }),
        ("health-small", vec2(960., 620.), |r| {
            health(r, 1, Some(Ok(demo::worn())))
        }),
        ("cables", vec2(1440., 900.), |r| {
            r.say("Test speed", "Testuj prędkość");
            r.say("Cables", "Kable");
        }),
        ("gear-mouse", vec2(1440., 900.), |r| gear_at(r, 0)),
        ("gear-clicks", vec2(1440., 900.), |r| gear_at(r, 1)),
        ("gear-reaction", vec2(1440., 900.), |r| gear_at(r, 2)),
        ("gear-keyboard", vec2(1440., 900.), |r| gear_at(r, 3)),
        ("gear-microphone", vec2(1440., 900.), |r| gear_at(r, 4)),
        ("gear-headphones", vec2(1440., 900.), |r| gear_at(r, 5)),
        ("gear-small", vec2(960., 620.), |r| gear_at(r, 0)),
        ("gear-dark", vec2(1440., 900.), |r| {
            r.app.settings.theme = Theme::Dark;
            gear_at(r, 3)
        }),
        ("join", vec2(1440., 900.), |r| {
            r.app.select("PCI1#USB(5)");
            r.frames(3, vec![]);
            r.say("Join with another port", "Połącz z innym portem")
        }),
        ("history", vec2(1440., 900.), |r| r.app.page = Page::History),
        ("connections", vec2(1440., 900.), |r| {
            r.app.page = Page::History;
            r.app.connections = true;
        }),
        ("settings", vec2(1440., 1100.), |r| {
            r.app.page = Page::Settings;
            r.app.case = true;
        }),
        ("panel", vec2(768., 684.), |r| {
            r.app.place = Some(platform_place(Surface::Panel));
            r.app.surface = Some(Surface::Panel);
            r.app.want = r.app.surface;
        }),
        ("toast", vec2(440., 228.), |r| {
            r.app.place = Some(platform_place(Surface::Toast));
            r.app.surface = Some(Surface::Toast);
            r.app.want = r.app.surface;
            r.app.opened = Instant::now();
            let tip = r.app.tip(&r.app.advice[0].clone()).unwrap();
            let port = r.app.advice[0].subject().into();
            r.app.toast = Some(Toast {
                port,
                title: tip.title,
                body: tip.body,
                test: false,
            });
        }),
    ];
    for (name, size, prepare) in views.into_iter().filter(|v| only.is_empty() || v.0 == only) {
        let state = separate(&base);
        let mut rig = Rig::new(pl, size);
        rig.scale = scale;
        rig.light(&state);
        // The desktop under the window, from a picture.
        if let Ok(path) = std::env::var("USBSCAPE_RENDER_BEHIND") {
            let i = image::open(path).unwrap().to_rgba8();
            let area = [i.width() as usize, i.height() as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(area, &i);
            let shot = glass::Shot {
                origin: [0, 0],
                image,
            };
            let e = rig.app.engine.as_ref().unwrap();
            rig.app.behind = Some(e.backdrop(None, &shot));
            rig.app.settings.theme = match std::env::var("USBSCAPE_RENDER_THEME").as_deref() {
                Ok("light") => Theme::Light,
                Ok("dark") => Theme::Dark,
                _ => Theme::System,
            };
            if let Ok(v) = std::env::var("USBSCAPE_RENDER_CLARITY") {
                rig.app.settings.clarity = v.parse().unwrap()
            }
        }
        prepare(&mut rig);
        rig.settle();
        let (w, h) = ((size.x * scale) as u32, (size.y * scale) as u32);
        let texture = offscreen(&state, w, h);
        let view = texture.create_view(&Default::default());
        let mut encoder = state.device.create_command_encoder(&Default::default());
        let shapes = std::mem::take(&mut rig.shapes);
        paint_to(
            &state,
            &rig.ctx,
            &mut encoder,
            &view,
            [w, h],
            shapes,
            rig.app.pal.paper,
        );
        state.queue.submit([encoder.finish()]);
        let rgba = read_back(&state, &texture, w, h).unwrap();
        assert!(rgba.iter().any(|b| *b < 90));
        let path = dir.join(format!("{name}.png"));
        image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8).unwrap();
        if name == "bench" {
            let t = rig.app.history[0].clone();
            let v = bench::verdict(&t, None, Lang(pl));
            let png = picture(&state, &t, &v, "PC, port 5", Lang(pl)).unwrap();
            std::fs::write(dir.join("card.png"), png).unwrap();
        }
    }
}
/// The graphics card refuses a picture that is made of itself. That ended the
/// program when a sheet opened in the same frame as the lens on a chart.
#[test]
fn sheets_open_over_every_piece_of_glass() {
    let instance = wgpu::Instance::default();
    let config = Default::default();
    let state = pollster::block_on(RenderState::create(
        &config, &instance, None, None, 1, false,
    ));
    let Ok(state) = state else {
        eprintln!("no graphics adapter here, nothing was drawn");
        return;
    };
    for page in [Page::Bench, Page::Map, Page::History, Page::Settings] {
        let mut rig = Rig::new(false, vec2(1200., 760.));
        rig.light(&state);
        rig.app.page = page;
        rig.app.map.lens = true;
        rig.app.bench.target = rig.app.snap.volumes()[1].2.guid.clone();
        rig.frames(3, vec![Event::PointerMoved(pos2(560., 420.))]);
        if page == Page::Bench {
            rig.click("Test again");
            assert!(rig.app.bench.consent.is_some());
            rig.frames(3, vec![]);
            rig.click("Cancel");
        }
        rig.app.all_news();
        rig.frames(3, vec![]);
        rig.click("Show me");
        rig.app.map.lens = true;
        rig.frames(3, vec![]);
        rig.app.settings.welcomed = false;
        rig.frames(3, vec![]);
        assert!(rig.app.engine.as_ref().unwrap().turns()[glass::SHEET] > 0);
    }
}
/// What a frame costs. A software adapter makes the work on pixels visible, and
/// that is the part a small graphics card feels.
#[test]
#[ignore = "requires a wgpu adapter, prints times"]
fn cost_of_a_frame() {
    let instance = wgpu::Instance::default();
    let config = Default::default();
    let state = pollster::block_on(RenderState::create(
        &config, &instance, None, None, 1, false,
    ));
    let state = state.unwrap();
    let mut picture = egui::ColorImage::filled([1500, 1000], Color32::GRAY);
    for (i, p) in picture.pixels.iter_mut().enumerate() {
        *p = Color32::from_rgb((i % 251) as u8, (i / 1500 % 241) as u8, 120)
    }
    let shot = glass::Shot {
        origin: [0, 0],
        image: picture,
    };
    type Step = fn(&mut Rig, usize) -> Vec<Event>;
    let still: Step = |_, _| vec![];
    let mouse: Step = |_, i| {
        let x = 420. + (i * 7 % 90) as f32;
        vec![Event::PointerMoved(pos2(x, 700.))]
    };
    let moved: Step = |r, i| {
        r.at = pos2(i as f32 * 3., i as f32 * 2.);
        vec![]
    };
    let video: Step = |r, _| {
        let shot = glass::Shot {
            origin: [0, 0],
            image: egui::ColorImage::filled([1500, 1000], Color32::GRAY),
        };
        let e = r.app.engine.as_ref().unwrap();
        r.app.behind = Some(e.backdrop(r.app.behind.take(), &shot));
        vec![]
    };
    for (name, panel, clarity, step) in [
        ("map, redrawn", false, 50, still),
        ("map, mouse", false, 50, mouse),
        ("map, window moves", false, 50, moved),
        ("map, window moves, clarity 0", false, 0, moved),
        ("map, desktop changes", false, 50, video),
        ("panel, redrawn", true, 50, still),
        ("panel, desktop changes", true, 50, video),
    ] {
        let place = platform_place(Surface::Panel);
        let size = if panel { place.size } else { vec2(1360., 850.) };
        let mut rig = Rig::new(true, size);
        if panel {
            rig.app.surface = Some(Surface::Panel);
            rig.app.want = rig.app.surface;
            rig.app.place = Some(place);
        }
        rig.app.settings.clarity = clarity;
        rig.light(&state);
        if panel || clarity > 0 {
            let e = rig.app.engine.as_ref().unwrap();
            rig.app.behind = Some(e.backdrop(None, &shot));
        }
        // The blinking cable to a better port has stopped.
        rig.app.map.pulse = Instant::now().checked_sub(map::PULSE).unwrap();
        rig.settle();
        let [w, h] = [size.x as u32, size.y as u32];
        let view = offscreen(&state, w, h).create_view(&Default::default());
        let (mut below, mut work, mut last) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
        let mut turns = Default::default();
        const N: usize = 24;
        for i in 0..N + 4 {
            let start = Instant::now();
            let events = step(&mut rig, i);
            if i == 4 {
                turns = rig.app.engine.as_ref().unwrap().turns()
            }
            rig.frame(events);
            state.device.poll(wgpu::PollType::Wait).unwrap();
            let middle = Instant::now();
            let mut encoder = state.device.create_command_encoder(&Default::default());
            let shapes = std::mem::take(&mut rig.shapes);
            let paper = rig.app.pal.paper;
            // The part that no graphics card takes over.
            let scale = rig.ctx.pixels_per_point();
            let mesh = rig.ctx.tessellate(shapes.clone(), scale);
            std::hint::black_box(mesh);
            let turned = middle.elapsed();
            let middle = Instant::now();
            paint_to(&state, &rig.ctx, &mut encoder, &view, [w, h], shapes, paper);
            state.queue.submit([encoder.finish()]);
            state.device.poll(wgpu::PollType::Wait).unwrap();
            if i >= 4 {
                below += middle - start - turned;
                work += turned;
                last += middle.elapsed()
            }
        }
        let ms = |d: Duration| d.as_secs_f32() * 1000. / N as f32;
        let now = rig.app.engine.as_ref().unwrap().turns();
        let drawn: Vec<_> = now.iter().zip(turns).map(|(a, b)| a - b).collect();
        println!(
            "{name}: scenes {:.1} + window {:.1} ms, {:.1} of it on the processor in any case, scenes drawn {drawn:?} of {N}",
            ms(below),
            ms(last),
            ms(work)
        );
    }
}
/// The tests of peripherals in the middle of their work.
fn gear_at(rig: &mut Rig, view: usize) {
    use {gear::View, input::*};
    rig.app.page = Page::Bench;
    rig.app.bench.mode = Mode::Gear;
    if view > 2 {
        rig.frames(2, vec![]);
        let names = [
            ("Keyboard", "Klawiatura"),
            ("Microphone", "Mikrofon"),
            ("Sound", "Dźwięk"),
        ];
        rig.say(names[view - 3].0, names[view - 3].1);
    }
    rig.frames(2, vec![]);
    let limit = Duration::from_millis(500);
    // Drawing takes a while, and the mouse should still move in the picture.
    let late = Duration::from_secs(if view == 0 { 5 } else { 0 });
    let start = Instant::now() - Duration::from_secs(9) + late;
    let ms = Duration::from_millis(1);
    let g = &mut rig.app.gear;
    let mut say = |at: Duration, what| {
        let from = None;
        let at = start + at;
        g.input.take(Tap { at, from, what }, limit, true)
    };
    match view {
        0 => {
            for i in 0..9490_u32 {
                // A hand slows down at times, and then some reports are empty.
                if i / 100 % 9 == 7 && i % 3 != 0 {
                    continue;
                }
                let a = i as f32 * 0.021;
                let by = [a.cos() * 5., a.sin() * 3.4 + 0.3];
                say(ms * i, What::Move(by))
            }
        }
        1 => {
            g.view = View::Clicks;
            for at in [100, 900, 1080, 2100, 2290, 3300, 3460, 4500, 4610, 4622] {
                say(ms * at, What::Button(0, true));
                say(
                    ms * (at + if at == 4610 { 5 } else { 60 }),
                    What::Button(0, false),
                )
            }
            say(ms * 5000, What::Button(1, true));
            say(ms * 5080, What::Button(1, false));
            for i in 0..7 {
                say(ms * (5100 + i), What::Wheel(i % 3 == 0))
            }
        }
        2 => {
            g.view = View::React;
            g.react.times = [231, 214, 252, 198, 226].map(|t| ms * t).into()
        }
        3 => {
            let held = [0x2a, 0x11, 0x1e, 0x39, 0x13, 0x1d, 0xe04d];
            for c in (1..0x40).chain([0x47, 0x48, 0xe048]) {
                say(ms * u32::from(c) * 40, What::Key(c, true));
                say(ms * (u32::from(c) * 40 + 30), What::Key(c, false))
            }
            for (i, c) in held.into_iter().enumerate() {
                say(ms * (4000 + i as u32 * 20), What::Key(c, true))
            }
        }
        _ => {
            let end = |name: &str, records, first, channels| audio::End {
                id: name.into(),
                name: name.into(),
                records,
                first,
                rate: 48_000,
                channels,
            };
            let l = rig.app.lang;
            let usb = l.t("Microphone (USB)", "Mikrofon (USB)");
            let cam = l.t("Microphone (webcam)", "Mikrofon (kamera)");
            let ears = l.t("Headphones (USB)", "Słuchawki (USB)");
            let box_ = l.t("Speakers", "Głośniki");
            let mut b = g.sound.as_ref().unwrap().board();
            b.ends = Some(vec![
                end(usb, true, true, 1),
                end(cam, true, false, 2),
                end(ears, false, true, 2),
                end(box_, false, false, 2),
            ]);
            if view == 5 {
                b.doing = audio::Doing::Tone;
                return;
            }
            b.rate = 48_000;
            b.take = (0..48_000 * 7)
                .map(|i| {
                    let t = i as f32 / 48_000.;
                    // Words with pauses between them.
                    let word = (t * 2.3).sin().max(0.) * (0.4 + 0.6 * (t * 17.).sin().abs());
                    let gap = f32::from(u8::from(t % 2.4 < 1.7));
                    (t * 1500.).sin() * word * gap * 0.55 + (t * 9000.).sin() * 0.0016
                })
                .collect();
        }
    }
}
fn tour_at(rig: &mut Rig, step: usize) {
    rig.app.start_tour();
    for _ in 0..step {
        rig.frame(vec![]);
        rig.key(egui::Key::ArrowRight);
    }
}
fn platform_place(surface: Surface) -> Place {
    let panel = surface == Surface::Panel;
    let pane = Vec2::from(if panel { PANEL } else { TOAST });
    let icon = Rect::from_center_size(pos2(554., 660.), vec2(32., 40.));
    Place {
        size: pane + vec2(48., if panel { 88. } else { 48. }),
        pane: Rect::from_min_size(pos2(24., 24.), pane),
        icon: panel.then_some(icon),
        corner: None,
        scale: 1.,
        behind: None,
    }
}
