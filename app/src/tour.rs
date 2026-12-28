//! The tour of the first start and the list of changes after an update. Both
//! point at the real window: a cable runs from the bubble to what it explains.
use crate::{glass::*, theme::*, widgets::*, window::TOP, *};
use egui::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// English and Polish.
type Both = (&'static str, &'static str);

/// Something in the window that a step points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Map,
    Usb4,
    Assistant,
    Tools,
    Test,
    History,
    Tray,
    Settings,
}
#[derive(Clone, Copy)]
struct Step {
    stop: Stop,
    title: Both,
    body: Both,
}
pub struct Tour {
    steps: Vec<Step>,
    at: usize,
    /// Movement starts anew with every tour.
    id: Id,
    /// The page and the choice from before, to return to.
    before: (Page, String, bool),
}
struct Item {
    title: Both,
    body: Both,
    stop: Option<Stop>,
}
struct News {
    version: &'static str,
    items: &'static [Item],
    fixes: &'static [Both],
}

const fn step(stop: Stop, title: Both, body: Both) -> Step {
    Step { stop, title, body }
}
const STEPS: [Step; 7] = [
    step(
        Stop::Map,
        (
            "Sockets on the left, devices on the right",
            "Po lewej gniazda, po prawej urządzenia",
        ),
        (
            "A cable is as thick as what the device can do and filled as far as it really goes. Click a device to see its details.",
            "Grubość kabla to możliwości urządzenia, a wypełnienie to jego prawdziwa prędkość. Kliknij urządzenie, żeby zobaczyć szczegóły.",
        ),
    ),
    step(
        Stop::Assistant,
        (
            "Orange means slower than it could be",
            "Pomarańczowy znaczy: wolniej, niż może",
        ),
        (
            "The port assistant lists what to move or which cable to check. When everything is fine, it says so.",
            "Asystent portów mówi, co przełożyć albo który kabel sprawdzić. Gdy wszystko jest w porządku, też to napisze.",
        ),
    ),
    step(
        Stop::Tools,
        ("Your view of the map", "Widok mapy"),
        (
            "Hide free ports, zoom in or take the magnifier. You can also drag the map and zoom with the wheel.",
            "Ukryj wolne porty, przybliż mapę albo weź lupę. Mapę przesuniesz też myszą, a kółkiem ją powiększysz.",
        ),
    ),
    step(
        Stop::Test,
        (
            "Test drives, cables and peripherals",
            "Sprawdź nośniki, kable i peryferia",
        ),
        (
            "A drive test starts only after you confirm the drive, and it deletes its own file at the end. You can also try your mouse, keyboard, microphone and headphones.",
            "Test nośnika rusza dopiero, gdy go potwierdzisz, a na końcu kasuje swój plik. Sprawdzisz tu też mysz, klawiaturę, mikrofon i słuchawki.",
        ),
    ),
    step(
        Stop::History,
        ("What happened before", "Co działo się wcześniej"),
        (
            "Test results stay here, and so does a log of connections. It shows a device that keeps dropping out.",
            "Tu zostają wyniki testów i dziennik połączeń. Zobaczysz w nim urządzenie, które samo się rozłącza.",
        ),
    ),
    step(
        Stop::Tray,
        (
            "Closing leaves it by the clock",
            "Po zamknięciu czeka przy zegarze",
        ),
        (
            "Click the USBscape icon there for a small panel with your devices.",
            "Kliknij tam ikonę USBscape, a otworzysz mały panel z urządzeniami.",
        ),
    ),
    step(
        Stop::Settings,
        ("Make it yours", "Ustaw po swojemu"),
        (
            "Choose the look and notifications, and arrange the ports as they are on your case. The tour is here too.",
            "Wybierz wygląd i powiadomienia, a porty ułóż tak, jak są na Twojej obudowie. Samouczek też tu znajdziesz.",
        ),
    ),
];
/// Newest first. Only what someone notices, the rest is in CHANGELOG.md.
const NEWS: [News; 9] = [
    News {
        version: "0.6.1",
        items: &[],
        fixes: &[(
            "Test again no longer closes the program when the drive already has a chart.",
            "Testuj ponownie nie zamyka już programu, gdy nośnik ma wykres.",
        )],
    },
    News {
        version: "0.6.0",
        items: &[Item {
            title: (
                "At home on Linux and macOS",
                "Jak u siebie w Linuksie i macOS",
            ),
            body: (
                "The icon by the clock, the small panel, notifications and starting with the system now work there too.",
                "Ikona przy zegarze, mały panel, powiadomienia i start z systemem działają teraz także tam.",
            ),
            stop: if cfg!(windows) {
                None
            } else {
                Some(Stop::Tray)
            },
        }],
        fixes: &[(
            "On Linux and macOS an update takes over from the old version that is still running.",
            "W Linuksie i macOS nowa wersja zastępuje starą, która jeszcze działa.",
        )],
    },
    News {
        version: "0.5.0",
        items: &[
            Item {
                title: ("How your disk is doing", "Jak się ma twój dysk"),
                body: (
                    "Temperature, hours of work, wear and bad sectors, read from the disk itself. The system asks for your consent first.",
                    "Temperatura, godziny pracy, zużycie i uszkodzone sektory, odczytane z samego dysku. System najpierw zapyta o zgodę.",
                ),
                stop: Some(Stop::Test),
            },
            Item {
                title: ("Memory cards", "Karty pamięci"),
                body: (
                    "A card shows up as soon as you put it in, also in the slot of the computer, and leaves without its reader.",
                    "Karta pojawia się zaraz po włożeniu, także w czytniku komputera, i wysuwa się bez odłączania czytnika.",
                ),
                stop: None,
            },
            Item {
                title: ("More kinds of devices", "Więcej rodzajów urządzeń"),
                body: (
                    "Sound cards, speakers, Wi-Fi, capture cards, tablets, scanners, security keys and others have their own pictures.",
                    "Karty dźwiękowe, głośniki, Wi-Fi, grabbery, tablety, skanery, klucze bezpieczeństwa i inne mają własne modele.",
                ),
                stop: Some(Stop::Map),
            },
        ],
        fixes: &[(
            "In a wide window controllers stand side by side, so everything on the map is larger.",
            "W szerokim oknie kontrolery stoją obok siebie, więc wszystko na mapie jest większe.",
        )],
    },
    News {
        version: "0.4.0",
        items: &[
            Item {
                title: ("Tests for peripherals", "Testy peryferiów"),
                body: (
                    "Reports of the mouse and worn buttons, keys held together, a trial recording and tones for headphones.",
                    "Raporty i zużyte przyciski myszy, klawisze trzymane naraz, próbne nagranie i dźwięki do sprawdzenia słuchawek.",
                ),
                stop: Some(Stop::Test),
            },
            Item {
                title: ("Join two ports", "Połącz dwa porty"),
                body: (
                    "When one socket shows up as two ports, click one of them on the map and join it with the other.",
                    "Gdy jedno gniazdo widać jako dwa porty, kliknij na mapie jeden z nich i połącz go z drugim.",
                ),
                stop: Some(Stop::Map),
            },
            Item {
                title: ("More about each device", "Więcej o urządzeniach"),
                body: (
                    "Free space and file system of every drive, also of the ones that Windows cannot open. The technical details lead to the Device Manager.",
                    "Wolne miejsce i system plików każdego nośnika, także takiego, którego Windows nie otwiera. Ze szczegółów technicznych przejdziesz do Menedżera urządzeń.",
                ),
                stop: None,
            },
        ],
        fixes: &[
            (
                "Moving the mouse draws the window again only when something in it changes. A fast gaming mouse used to keep the graphics card busy, even over other programs.",
                "Ruch myszy rysuje okno od nowa tylko wtedy, gdy coś się w nim zmienia. Szybka mysz do gier zajmowała kartę graficzną nawet nad innymi programami.",
            ),
            (
                "Microphones have their own picture and are not shown as headphones.",
                "Mikrofony mają własny model i nie są już pokazywane jako słuchawki.",
            ),
        ],
    },
    News {
        version: "0.3.3",
        items: &[],
        fixes: &[(
            "Automatic glass no longer turns frosted on screens faster than 90 Hz.",
            "Szkło w trybie automatycznym nie robi się już matowe na ekranach szybszych niż 90 Hz.",
        )],
    },
    News {
        version: "0.3.2",
        items: &[Item {
            title: (
                "Lighter on the graphics card",
                "Mniejsze obciążenie karty graficznej",
            ),
            body: (
                "Glass is drawn again only where something changed. The program also uses the graphics card that your screen is plugged into.",
                "Szkło rysuje się od nowa tylko tam, gdzie coś się zmieniło. Program używa też tej karty graficznej, do której podłączony jest ekran.",
            ),
            stop: None,
        }],
        fixes: &[],
    },
    News {
        version: "0.3.1",
        items: &[Item {
            title: (
                "The tray panel opens at once",
                "Panel z zasobnika otwiera się od razu",
            ),
            body: (
                "The program keeps it ready in the background. That takes more memory, but no processor time.",
                "Program trzyma go gotowego w tle. Zajmuje przez to więcej pamięci, ale nie obciąża procesora.",
            ),
            stop: None,
        }],
        fixes: &[],
    },
    News {
        version: "0.3.0",
        items: &[
            Item {
                title: ("A tour of the program", "Samouczek"),
                body: (
                    "It shows the most important places in the window. Start it in Settings whenever you like.",
                    "Pokazuje najważniejsze miejsca w oknie. Włączysz go w ustawieniach, kiedy chcesz.",
                ),
                stop: Some(Stop::Settings),
            },
            Item {
                title: ("What's new after an update", "Nowości po aktualizacji"),
                body: (
                    "This list appears once and covers everything since the version you had.",
                    "Ta lista pojawia się raz i obejmuje wszystko od Twojej poprzedniej wersji.",
                ),
                stop: None,
            },
        ],
        fixes: &[(
            "The window can be moved and closed while a question is open.",
            "Okno da się przesunąć i zamknąć, gdy program o coś pyta.",
        )],
    },
    News {
        version: "0.2.0",
        items: &[
            Item {
                title: ("USB4 sockets", "Gniazda USB4"),
                body: (
                    "The map recognises them by their controller and shows the speed of Thunderbolt docks.",
                    "Mapa rozpoznaje je po kontrolerze i pokazuje prędkość stacji dokujących Thunderbolt.",
                ),
                stop: Some(Stop::Usb4),
            },
            Item {
                title: ("Better advice", "Lepsze porady"),
                body: (
                    "The cable comes first, and no advice leads to a port that may be the same socket.",
                    "Najpierw każą sprawdzić kabel i nie odsyłają do portu, który może być tym samym gniazdem.",
                ),
                stop: Some(Stop::Assistant),
            },
            Item {
                title: ("One installer", "Jeden instalator"),
                body: (
                    "It installs, updates and repairs the program and keeps your settings.",
                    "Instaluje, aktualizuje i naprawia program, a ustawienia zostawia.",
                ),
                stop: None,
            },
        ],
        fixes: &[
            (
                "The panel by the clock no longer flashes empty when it opens.",
                "Panel przy zegarze nie miga już pusty przy otwieraniu.",
            ),
            (
                "Keyboards with macros are not shown as mice.",
                "Klawiatury z makrami nie są już pokazywane jako myszki.",
            ),
            (
                "The current in mA is called declared, because nobody measures it.",
                "Prąd w mA jest opisany jako deklarowany, bo nikt go nie mierzy.",
            ),
        ],
    },
];

fn number(version: &str) -> [u32; 3] {
    let mut parts = version.split('.').map(|p| p.parse().unwrap_or(0));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}
fn since(version: &str) -> impl Iterator<Item = &'static News> {
    let old = number(version);
    NEWS.iter().filter(move |n| number(n.version) > old)
}
/// Settings of older versions do not say what their owner has seen.
pub fn recall(s: &mut Settings, used: bool) {
    if s.seen.is_empty() {
        s.toured = used;
        s.seen = if used { "0.1.0" } else { VERSION }.into();
    }
}
/// Beside the target, where the bubble covers neither it nor the window's edge.
fn place(area: Rect, target: Option<Rect>, size: Vec2, right: bool) -> Rect {
    let inside = |c: Pos2| {
        let room = area.shrink2(size.min(area.size()) * 0.5);
        Rect::from_center_size(c.clamp(room.min, room.max), size)
    };
    let Some(t) = target else {
        return inside(area.center());
    };
    let (c, far) = (t.center(), size * 0.5 + Vec2::splat(76.));
    // Not straight in front of it, so that the cable has some slack.
    let mut spots = [
        pos2(c.x + 110., t.bottom() + far.y),
        pos2(c.x + 110., t.top() - far.y),
        pos2(t.left() - far.x, c.y - 80.),
        pos2(t.right() + far.x, c.y + 60.),
    ];
    if right {
        spots.rotate_right(1)
    }
    let mut spots = spots.into_iter().map(inside);
    let free = |b: &Rect| !b.intersects(t.expand(34.));
    spots.find(free).unwrap_or_else(|| {
        let left = area.left_bottom() + vec2(size.x, -size.y) * 0.5;
        inside(left)
    })
}
/// Where the cable leaves the bubble, where it ends, and the way it goes in.
fn ends(bubble: Rect, t: Rect) -> (Pos2, Pos2, Vec2) {
    // A little towards the middle of the target, but not far to the side.
    let near = |t: Rangef, from: f32| {
        let edge = t.shrink((t.span() * 0.5).min(16.));
        edge.clamp(t.center().clamp(from - 70., from + 70.))
    };
    let from = bubble.center();
    if bubble.top() > t.bottom() || bubble.bottom() < t.top() {
        let x = near(t.x_range(), from.x);
        if bubble.top() > t.bottom() {
            (
                pos2(from.x, bubble.top()),
                pos2(x, t.bottom()),
                vec2(0., -1.),
            )
        } else {
            (
                pos2(from.x, bubble.bottom()),
                pos2(x, t.top()),
                vec2(0., 1.),
            )
        }
    } else {
        let y = near(t.y_range(), from.y);
        if bubble.left() > t.right() {
            (
                pos2(bubble.left(), from.y),
                pos2(t.right(), y),
                vec2(-1., 0.),
            )
        } else {
            (
                pos2(bubble.right(), from.y),
                pos2(t.left(), y),
                vec2(1., 0.),
            )
        }
    }
}
impl App {
    /// The tour or the news lie over the window.
    pub fn guided(&self) -> bool {
        self.tour.is_some() || self.news.is_some()
    }
    /// Start what the user has not seen yet, but never in the way of a task.
    pub fn guide(&mut self) {
        let idle = self.page == Page::Map
            && self.snap.generation > 0
            && self.bench.consent.is_none()
            && self.bench.active.is_none();
        if !idle || self.guided() || self.greeting() {
            return;
        }
        if !self.settings.toured {
            self.start_tour()
        } else if since(&self.settings.seen).next().is_some() {
            self.news = Some(self.settings.seen.clone())
        }
    }
    pub fn start_tour(&mut self) {
        self.begin(STEPS.to_vec())
    }
    /// Every version, from the settings.
    pub fn all_news(&mut self) {
        self.news = Some(String::new())
    }
    fn begin(&mut self, mut steps: Vec<Step>) {
        steps.retain(|s| match s.stop {
            Stop::Tray => self.tray || self.demo,
            Stop::Usb4 => self.subject(s.stop).is_some(),
            _ => true,
        });
        if steps.is_empty() {
            return self.end_tour();
        }
        self.news = None;
        let before = (self.page, self.select.clone(), self.map.quiet);
        self.tour = Some(Tour {
            steps,
            at: 0,
            id: Id::new(("tour", Instant::now())),
            before,
        });
        self.enter();
    }
    /// The port that a step talks about.
    fn subject(&self, stop: Stop) -> Option<String> {
        let ports = self.snap.ports();
        let port = match stop {
            Stop::Usb4 => ports.iter().find(|p| p.usb4),
            Stop::Map => {
                let used = |p: &&&usb_core::Port| p.device.is_some() && !p.internal;
                let slow = self.advice.first().map(|a| a.subject());
                let slow = slow.and_then(|k| ports.iter().filter(used).find(|p| p.key == k));
                slow.or_else(|| ports.iter().find(used))
            }
            _ => None,
        };
        port.map(|p| p.key.clone())
    }
    fn enter(&mut self) {
        let Some(t) = &self.tour else { return };
        let stop = t.steps[t.at].stop;
        self.map.filters = false;
        self.map.lens = false;
        match stop {
            Stop::Map | Stop::Usb4 => {
                let key = self.subject(stop).unwrap_or_default();
                self.select(&key);
                self.map.reveal = true;
            }
            _ => {
                self.select.clear();
                self.map.quiet = false;
            }
        }
        self.page = page(stop);
    }
    fn walk(&mut self, by: isize) {
        let Some(t) = &mut self.tour else { return };
        match t.at.checked_add_signed(by) {
            Some(at) if at < t.steps.len() => {
                t.at = at;
                self.enter()
            }
            Some(_) => self.end_tour(),
            None => {}
        }
    }
    /// Seen to the end, skipped, or closed together with the window.
    pub fn end_tour(&mut self) {
        self.news = None;
        self.settings.toured = true;
        self.settings.seen = VERSION.into();
        if let Some(t) = self.tour.take() {
            (self.page, self.select, self.map.quiet) = t.before;
        }
    }
    pub fn tour_view(&mut self, ui: &mut Ui, r: Rect, tabs: &[(Page, Rect)]) {
        let Some(t) = &self.tour else { return };
        let (at, all, step, id) = (t.at, t.steps.len(), t.steps[t.at], t.id);
        // The tray menu can ask for another page meanwhile.
        self.page = page(step.stop);
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().clone();
        let veil = self.veil(ui, r);
        let tab = |page| tabs.iter().find(|t| t.0 == page).map(|t| t.1);
        let target = match step.stop {
            Stop::Map | Stop::Usb4 => self.map.mark,
            Stop::Assistant => self.inspector_rect(r),
            Stop::Tools => self.map_panes(r).first().copied(),
            // Only on Windows the button is part of the window.
            Stop::Tray if cfg!(any(windows, test)) => Some(rect(r.right() - 52., 12., 44., 40.)),
            Stop::Tray => None,
            _ => tab(self.page),
        };
        let target = target.map(|t| t.expand(5.).intersect(r.shrink(5.)));
        let target = target.filter(|t| t.is_positive());

        let (title, body) = (
            l.t(step.title.0, step.title.1),
            l.t(step.body.0, step.body.1),
        );
        let body = match step.stop {
            Stop::Tray if !platform::panels() && !self.demo => l
                .t(
                    "Click the USBscape icon there for a list of your devices.",
                    "Kliknij tam ikonę USBscape, a zobaczysz listę urządzeń.",
                )
                .into(),
            Stop::Tray if cfg!(any(windows, test)) && !self.settings.hotkey.is_empty() => {
                format!(
                    "{body} {} Win + Shift + {}.",
                    l.t("Or press", "Albo naciśnij"),
                    self.settings.hotkey
                )
            }
            _ => body.into(),
        };
        let wide = 390_f32.min(r.width() - 40.);
        let pad = 26.;
        let text_width = wide - pad * 2.;
        let mut unseen = p.clone();
        unseen.set_invisible();
        let head = para(&unseen, r.min, title, 18., true, text_width, pal.ink);
        let tall = para(&unseen, r.min, &body, 13.5, false, text_width, pal.sub);
        let size = vec2(wide, pad * 2. + head + 6. + tall + 18. + 38.);
        let area = Rect::from_min_max(pos2(r.left() + 20., TOP + 4.), r.max - Vec2::splat(20.));
        let goal = place(area, target, size, step.stop == Stop::Map);
        let motion = self.motion();
        // The bubble and the plug travel to the next place together.
        let go = |name: &str, x: f32| spring(&ctx, id.with(name), x, motion, 190., 25.).0;
        let bubble = Rect::from_center_size(
            pos2(go("x", goal.center().x), go("y", goal.center().y)),
            size,
        );
        if let Some(t) = target {
            let ring = Rect::from_min_max(
                pos2(go("l", t.left()), go("t", t.top())),
                pos2(go("r", t.right()), go("b", t.bottom())),
            );
            let edge = Stroke::new(2.5_f32, pal.brand);
            p.rect_stroke(ring, 13, edge, StrokeKind::Outside);
            let (from, to, way) = ends(bubble, ring);
            // The housing of the plug, then its metal end in the ring.
            let along = |a: f32, b: f32, w: f32| {
                let side = vec2(way.y, way.x) * w * 0.5;
                Rect::from_two_pos(to - way * a - side, to - way * b + side)
            };
            let sag = ((from - to).length() * 0.5).clamp(16., 90.);
            let path = epaint::CubicBezierShape::from_points_stroke(
                [
                    from - way * 10.,
                    from + way * sag,
                    to - way * (24. + sag),
                    to - way * 22.,
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::NONE,
            )
            .flatten(Some(0.1));
            tube(&p, &path, 8., 4.5, pal.brand, pal);
            p.rect_filled(along(9., 1., 11.), 1, pal.sub);
            p.rect_filled(along(26., 8., 17.), 4, pal.brand);
        }
        self.capture(ui, glass::SHEET, &[bubble]);
        let look = Look {
            level: glass::SHEET,
            ..self.look(20., 1.)
        };
        let blob = [Blob::pane(bubble, 16.).tint(2.)];
        pour(&p, self.engine.as_ref(), self.finish(), &blob, &look);
        let inner = bubble.shrink(pad);
        para(&p, inner.min, title, 18., true, text_width, pal.ink);
        let y = inner.top() + head + 6.;
        para(
            &p,
            pos2(inner.left(), y),
            &body,
            13.5,
            false,
            text_width,
            pal.sub,
        );

        let last = at + 1 == all;
        let next = if last {
            l.t("Done", "Gotowe")
        } else {
            l.t("Next", "Dalej")
        };
        let button = Rect::from_min_max(inner.max - vec2(104., 38.), inner.max);
        let mut by = 0;
        if primary(ui, "tour-next", button, next, pal) {
            by = 1
        }
        let mid = button.center().y;
        if at > 0 {
            let to = pos2(button.left() - 20., mid);
            if link_right(ui, "tour-back", to, l.t("Back", "Wstecz"), pal.ink).clicked() {
                by = -1
            }
        }
        let mut x = inner.left();
        let skip = !last && {
            let name = l.t("Skip", "Pomiń");
            let res = link(ui, "tour-skip", pos2(x, mid), name, pal.ink);
            x = res.rect.right() + 12.;
            res.clicked()
        };
        if all > 1 {
            let s = format!("{} {} {all}", at + 1, l.t("of", "z"));
            text(&p, pos2(x, mid), &s, 13., false, pal.sub);
        }
        // People click what is pointed at.
        let on_target = |m| target.is_some_and(|t| t.contains(m));
        if veil.clicked() && veil.interact_pointer_pos().is_some_and(on_target) {
            by = 1
        }
        let free = ctx.memory(|m| m.focused().is_none());
        ctx.input(|i| {
            if i.key_pressed(Key::ArrowRight) || free && i.key_pressed(Key::Enter) {
                by = 1
            } else if i.key_pressed(Key::ArrowLeft) {
                by = -1
            }
        });
        if skip {
            self.end_tour()
        } else if by != 0 {
            self.walk(by);
            ctx.request_repaint()
        }
    }
    pub fn news_view(&mut self, ui: &mut Ui, r: Rect) {
        let Some(old) = self.news.clone() else { return };
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        self.veil(ui, r);
        let steps: Vec<_> = since(&old)
            .flat_map(|n| n.items)
            .filter_map(|i| Some(step(i.stop?, i.title, i.body)))
            .collect();
        // Nothing to point at means a short list.
        let tall = if steps.is_empty() { 300. } else { 560. };
        let size = vec2(600., (r.height() - TOP - 36.).min(tall));
        let sheet = Rect::from_center_size(r.center() + vec2(0., 24.), size);
        self.capture(ui, glass::SHEET, &[sheet]);
        let look = Look {
            level: glass::SHEET,
            ..self.look(22., 1.)
        };
        let blob = [Blob::pane(sheet, 18.).tint(2.)];
        pour(&p, self.engine.as_ref(), self.finish(), &blob, &look);
        let inner = sheet.shrink2(vec2(36., 30.));
        let title = l.t("What's new in USBscape", "Co nowego w USBscape");
        text(&p, inner.min + vec2(0., 12.), title, 23., true, pal.ink);
        let foot = inner.bottom() - 44.;
        let list = Rect::from_min_max(inner.min + vec2(0., 44.), pos2(inner.right(), foot - 16.));
        scroll(ui, "news", list, |ui, r| {
            let p = ui.painter().clone();
            let x = r.left() + 84.;
            let w = r.right() - x - 14.;
            let mut y = r.top() + 4.;
            for n in since(&old) {
                text(&p, pos2(r.left(), y + 10.), n.version, 19., true, pal.ink);
                for i in n.items {
                    let (title, body) = (l.t(i.title.0, i.title.1), l.t(i.body.0, i.body.1));
                    y += para(&p, pos2(x, y), title, 14.5, true, w, pal.ink) + 1.;
                    y += para(&p, pos2(x, y), body, 13.5, false, w, pal.sub) + 13.;
                }
                y += 3.;
                let name = l.t("Fixed", "Poprawione");
                if !n.fixes.is_empty() {
                    y += para(&p, pos2(x, y), name, 14.5, true, w, pal.ink) + 1.;
                }
                for f in n.fixes {
                    y += para(&p, pos2(x, y), l.t(f.0, f.1), 13.5, false, w, pal.sub) + 5.;
                }
                y += 24.;
            }
            y - r.top()
        });
        let go = rect(inner.right() - 170., foot, 170., 44.);
        if steps.is_empty() {
            if primary(ui, "news-done", go, l.t("Got it", "Rozumiem"), pal) {
                self.end_tour()
            }
            return;
        }
        if primary(ui, "news-show", go, l.t("Show me", "Pokaż w oknie"), pal) {
            return self.begin(steps);
        }
        let done = pos2(inner.left(), go.center().y);
        if link(ui, "news-done", done, l.t("Got it", "Rozumiem"), pal.ink).clicked() {
            self.end_tour()
        }
    }
}
fn page(stop: Stop) -> Page {
    match stop {
        Stop::Test => Page::Bench,
        Stop::History => Page::History,
        Stop::Settings => Page::Settings,
        _ => Page::Map,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_tells_only_what_is_new() {
        assert_eq!(since("0.2.0").map(|n| n.version).last(), Some("0.3.0"));
        assert_eq!(since("0.1.0").count(), NEWS.len());
        assert_eq!(since("0.3.0").map(|n| n.version).last(), Some("0.3.1"));
        assert_eq!(since(VERSION).count(), 0);
        assert_eq!(since("0.10.0").count(), 0);
        // Settings from before this list, and a first start.
        for (used, seen) in [(true, "0.1.0"), (false, VERSION)] {
            let mut s = Settings::default();
            recall(&mut s, used);
            assert_eq!((s.toured, s.seen.as_str()), (used, seen));
        }
    }
    #[test]
    fn the_changelog_knows_every_version() {
        for log in [
            include_str!("../../CHANGELOG.md"),
            include_str!("../../CHANGELOG.pl.md"),
        ] {
            for v in NEWS.iter().map(|n| n.version).chain([VERSION]) {
                assert!(log.contains(&format!("\n## {v} (20")), "{v}");
            }
        }
    }
    /// `python3 site/build.py` brings it up to date.
    #[test]
    fn the_web_page_offers_this_version() {
        let page = include_str!("../../site/index.html");
        assert!(page.contains(&format!("USBscape-Setup-{VERSION}-x64.exe")));
        assert!(page.contains(&format!("id=\"v{}\"", VERSION.replace('.', "-"))));
    }
    #[test]
    fn a_bubble_never_covers_what_it_explains() {
        let area = rect(20., 92., 920., 508.);
        for t in [
            rect(300., 10., 130., 46.),
            rect(590., 88., 350., 512.),
            rect(300., 550., 290., 50.),
            rect(900., 10., 50., 46.),
            rect(40., 300., 500., 60.),
        ] {
            let b = place(area, Some(t), vec2(390., 200.), false);
            assert!(
                !b.intersects(t) && area.expand(0.1).contains_rect(b),
                "{t:?} {b:?}"
            );
        }
    }
}
