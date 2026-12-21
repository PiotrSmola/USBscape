//! The map: controllers, sockets and devices drawn like a wiring diagram.
use crate::{glass::*, icons::*, theme::*, widgets::*, *};
use egui::{epaint::CubicBezierShape, *};
use usb_core::{Hub, Port, Speed};

const PITCH: f32 = 64.;
const CARD: f32 = 220.;
const CARD_SIZE: Vec2 = vec2(230., 48.);
const NEXT: f32 = 496.;

struct Row<'a> {
    /// More than one entry stands for a run of free sockets.
    ports: Vec<&'a Port>,
    pos: Pos2,
}
struct Bus<'a> {
    hub: &'a Hub,
    x: f32,
    top: f32,
    bottom: f32,
    root: Option<usize>,
    link: Option<(Pos2, Speed)>,
}
/// The suggested port pulses only briefly. An idle window must not redraw.
const PULSE: Duration = Duration::from_secs(6);

#[derive(Default)]
struct Plan<'a> {
    rows: Vec<Row<'a>>,
    buses: Vec<Bus<'a>>,
    size: Vec2,
}
struct Rules<'a> {
    map: &'a MapState,
    expert: bool,
    targets: HashSet<&'a str>,
}
impl Rules<'_> {
    fn hidden(&self, p: &Port) -> bool {
        let free = p.device.is_none() && p.error.is_none();
        let internal = p.internal && !self.map.internal && !self.expert && !p.contains_disk();
        // Soldered sockets without a device never matter to a person.
        internal
            || free && (self.map.empty_hidden || p.internal && !self.expert)
            || self.map.disks && !p.contains_disk()
    }
    fn rows<'a>(&self, hub: &'a Hub) -> Vec<Vec<&'a Port>> {
        let mut out: Vec<Vec<&Port>> = Vec::new();
        let mut run = false;
        for p in hub.ports.iter().filter(|p| !self.hidden(p)) {
            let plain = p.device.is_none()
                && p.error.is_none()
                && !self.expert
                && !self.targets.contains(p.key.as_str());
            match out.last_mut() {
                Some(last) if run && plain && last[0].type_c == p.type_c => last.push(p),
                _ => out.push(vec![p]),
            }
            run = plain;
        }
        out
    }
}
impl<'a> Plan<'a> {
    fn new(s: &'a Snapshot, rules: &Rules) -> Self {
        let mut plan = Self::default();
        let mut y = 74.;
        for (i, h) in s.roots.iter().enumerate() {
            let mut free = vec![y; 8];
            let rows = rules.rows(h);
            if rows.is_empty() && rules.map.disks {
                continue;
            }
            plan.hub(h, rows, rules, Some(i), 0, y, None, &mut free);
            y = free.iter().copied().fold(y, f32::max) + 74.;
        }
        plan.size.y = (y - 74. - PITCH + 30.).max(60.);
        plan
    }
    #[allow(clippy::too_many_arguments)]
    fn hub(
        &mut self,
        hub: &'a Hub,
        rows: Vec<Vec<&'a Port>>,
        rules: &Rules,
        root: Option<usize>,
        depth: usize,
        start: f32,
        link: Option<(Pos2, Speed)>,
        free: &mut Vec<f32>,
    ) {
        let x = depth as f32 * NEXT;
        let n = rows.len().max(1) as f32;
        free[depth] = start + n * PITCH;
        self.buses.push(Bus {
            hub,
            x,
            top: start - 18.,
            bottom: start + (n - 1.) * PITCH + 18.,
            root,
            link,
        });
        self.size.x = self.size.x.max(x + CARD + CARD_SIZE.x);
        for (i, ports) in rows.into_iter().enumerate() {
            let pos = pos2(x, start + i as f32 * PITCH);
            let device = ports[0].device.as_ref();
            if let Some(d) = device
                && let Some(sub) = &d.hub
                && !rules.map.folded.contains(&ports[0].key)
                && depth + 1 < free.len()
            {
                let inner = rules.rows(sub);
                if !inner.is_empty() {
                    // Centre a child next to its card while columns stay in order.
                    let want = pos.y - ((inner.len() - 1) / 2) as f32 * PITCH;
                    let from = pos + vec2(CARD + CARD_SIZE.x, 0.);
                    let at = want.max(free[depth + 1]);
                    let link = Some((from, d.speed));
                    self.hub(sub, inner, rules, None, depth + 1, at, link, free);
                }
            }
            self.rows.push(Row { ports, pos });
        }
    }
}
/// A bubble next to a socket, drawn on glass after the map itself.
pub struct Callout {
    pub body: Rect,
    pub drop: Pos2,
    pub scale: f32,
    pub tip: words::Tip,
    pub subject: String,
}
pub const INSPECTOR: f32 = 344.;
const TOOLS: [(Icon, &str, &str); 7] = [
    (Icon::Advice, "Port assistant", "Asystent portów"),
    (Icon::Filter, "Filters", "Filtry"),
    (Icon::Minus, "Zoom out", "Pomniejsz"),
    (Icon::Plus, "Zoom in", "Powiększ"),
    (Icon::Fit, "Fit to window", "Dopasuj do okna"),
    (Icon::Lens, "Magnifier", "Lupa"),
    (Icon::Refresh, "Refresh", "Odśwież"),
];
impl App {
    pub fn assistant_open(&self) -> bool {
        self.select.is_empty() && !self.map.quiet && self.snap.generation > 0
    }
    pub fn inspector_rect(&self, r: Rect) -> Option<Rect> {
        let open = !self.select.is_empty() || self.assistant_open();
        open.then(|| {
            Rect::from_min_max(
                pos2(r.right() - 20. - INSPECTOR, r.top() + 86.),
                r.max - vec2(20., 18.),
            )
        })
    }
    fn tools_rect(&self, r: Rect) -> Rect {
        let right = self.inspector_rect(r).map_or(r.right(), |i| i.left()) - 20.;
        let w = TOOLS.len() as f32 * 38. + 14.;
        rect(right - w, r.bottom() - 64., w, 46.)
    }
    fn filter_rect(&self, r: Rect) -> Rect {
        let t = self.tools_rect(r);
        rect(t.left(), t.top() - 142., 286., 128.)
    }
    pub fn map_panes(&self, r: Rect) -> Vec<Rect> {
        let mut v = vec![self.tools_rect(r)];
        v.extend(self.inspector_rect(r));
        if self.map.filters {
            v.push(self.filter_rect(r))
        }
        v
    }
    /// Cards, sockets and lines. Returns the bubbles that belong on glass.
    pub fn map_view(&mut self, ui: &mut Ui, r: Rect, busy: bool) -> Vec<Callout> {
        let (l, pal, snap) = (self.lang, self.pal, self.snap.clone());
        let ctx = ui.ctx().clone();
        let p = ui.painter().with_clip_rect(r);
        let open = Rect::from_min_max(
            r.min + vec2(64., if r.width() < 1200. { 122. } else { 96. }),
            pos2(
                self.inspector_rect(r).map_or(r.right(), |i| i.left()) - 40.,
                r.bottom() - 78.,
            ),
        );
        if snap.roots.is_empty() {
            let (title, body) = if snap.generation == 0 {
                (l.t("Looking for USB devices…", "Szukam urządzeń USB…"), "")
            } else {
                (
                    l.t("No USB controllers found", "Nie znaleziono kontrolerów USB"),
                    l.t(
                        "The system does not share USB information here. Run with --demo to look around.",
                        "System nie udostępnia tu informacji o USB. Uruchom z --demo, żeby się rozejrzeć.",
                    ),
                )
            };
            centered(&p, open.center(), title, 20., true, pal.ink);
            centered(
                &p,
                open.center() + vec2(0., 28.),
                body,
                13.5,
                false,
                pal.sub,
            );
            return vec![];
        }
        let advice = self.advice.clone();
        let rules = Rules {
            map: &self.map,
            expert: self.settings.expert,
            targets: advice.iter().filter_map(|a| a.target()).collect(),
        };
        let plan = Plan::new(&snap, &rules);
        if self.map.size != plan.size && self.map.size != Vec2::ZERO && self.map.zoom < 1. {
            self.map.fit = true
        }
        self.map.size = plan.size;
        let canvas = ui.interact(r, Id::new("canvas"), Sense::click_and_drag());
        if canvas.dragged() {
            self.map.pan += canvas.drag_delta()
        }
        if canvas.double_clicked() {
            self.map.fit = true
        } else if canvas.clicked() {
            self.select.clear();
            self.map.filters = false;
        }
        if self.map.fit {
            let z = (open.width() / plan.size.x).min(open.height() / plan.size.y);
            self.map.zoom = z.clamp(0.68, 1.);
            self.map.pan = open.min - r.min;
            self.map.fit = false;
            self.map.reveal = true;
        }
        if std::mem::take(&mut self.map.reveal)
            && let Some(row) = plan
                .rows
                .iter()
                .find(|w| w.ports.iter().any(|p| p.key == self.select))
        {
            let z = self.map.zoom;
            let min = r.min + self.map.pan + row.pos.to_vec2() * z;
            let seen = Rect::from_min_size(min, vec2(CARD + CARD_SIZE.x, 40.) * z);
            let shift = |a: f32, b: f32, from: f32, to: f32| {
                if a < from { from - a } else { (to - b).min(0.) }
            };
            self.map.pan += vec2(
                shift(seen.left(), seen.right(), open.left(), open.right()),
                shift(seen.top(), seen.bottom(), open.top(), open.bottom()),
            );
        }
        let pointer = ctx.pointer_hover_pos().filter(|_| !busy);
        let free = |m: &Pos2| {
            r.contains(*m) && m.y > 76. && !self.map_panes(r).iter().any(|g| g.contains(*m))
        };
        if let Some(m) = pointer.filter(free) {
            let (wheel, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            self.zoom_at(m - r.min, (wheel * 0.003).exp() * pinch);
        }
        let z = self.map.zoom;
        let origin = r.min + self.map.pan;
        let at = |v: Pos2| origin + v.to_vec2() * z;
        let size = |s: f32| (s * z * 2.).round() * 0.5;
        let motion = self.motion();
        // Rows glide to a new place when something above them appears.
        let glide = |key: &str, y: f32| {
            let id = Id::new(("row", key));
            spring(&ctx, id, y, motion, 260., 26.).0
        };
        for bus in &plan.buses {
            if let Some((from, speed)) = bus.link {
                let y = from.y.clamp(bus.top + 6., bus.bottom - 6.);
                let (a, b) = (at(from), at(pos2(bus.x, y)));
                let bend = vec2((b.x - a.x) * 0.5, 0.);
                p.add(CubicBezierShape::from_points_stroke(
                    [a, a + bend, b - bend, b],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(3. * z, pal.speed(speed)),
                ));
            }
            let body = Rect::from_min_max(
                at(pos2(bus.x - 4., bus.top)),
                at(pos2(bus.x + 4., bus.bottom)),
            );
            p.rect_filled(body, 3. * z, pal.ink);
            let Some(index) = bus.root else { continue };
            let (title, mut note) = self.root_name(bus.hub, index);
            if self.settings.expert && !bus.hub.name.is_empty() {
                note = bus.hub.name.clone();
            }
            let head = pos2(bus.x - 12., bus.top - 36.);
            text(&p, at(head), &title, size(16.), true, pal.ink);
            let (note, c) = match bus.hub.error {
                Some(code) => (
                    format!("{note} · {} ({code})", l.t("no access", "brak dostępu")),
                    pal.warn,
                ),
                None => (note, pal.sub),
            };
            let w = 480. * z;
            cropped(&p, at(head + vec2(0., 20.)), &note, size(12.), w, false, c);
        }
        let needle = self.search.trim().to_lowercase();
        let mut picked = None;
        let mut fold = None;
        let mut callouts = vec![];
        let mut seen = HashMap::new();
        for row in &plan.rows {
            let port = row.ports[0];
            let device = port.device.as_ref();
            let y = glide(&port.key, row.pos.y);
            let a = at(pos2(row.pos.x, y));
            let target = advice
                .iter()
                .find(|a| a.target() == Some(port.key.as_str()));
            let slow = advice.iter().any(|a| a.subject() == port.key);
            let bad = device.is_some_and(|d| d.failed()) || port.error.is_some() || slow;
            let c = match device {
                _ if bad => pal.speed(Speed::High).lerp_to_gamma(ORANGE, 1.),
                Some(d) => pal.speed(d.speed),
                None => pal.faint,
            };
            let name = match row.ports.len() {
                1 => self.port_name(port),
                n => {
                    let kind = if port.type_c {
                        "USB-C"
                    } else {
                        l.t("Ports", "Porty")
                    };
                    format!("{kind} {}–{}", port.number, row.ports[n - 1].number)
                }
            };
            let words = match device {
                Some(d) => format!(
                    "{name} {} {} {} {} {}",
                    d.id.name,
                    d.hardware_id(),
                    l.kind(d.kind()),
                    d.id.manufacturer,
                    self.whereabouts(port, d),
                )
                .to_lowercase(),
                None => format!("{name} {}", l.t("free", "wolny")).to_lowercase(),
            };
            let hit_search = needle.is_empty() || words.contains(&needle);
            let mut q = p.clone();
            if !hit_search {
                q.set_opacity(0.22)
            }
            let q = &q;
            let selected = self.select == port.key;
            let socket_at = Rect::from_center_size(a + vec2(37., 0.) * z, vec2(36., 18.) * z);
            let label_at = a + vec2(66., -12.) * z;
            let heavy = device.is_some_and(|d| d.speed >= Speed::Super);
            if let Some(d) = device {
                let card = Rect::from_min_size(a + vec2(CARD, -24.) * z, CARD_SIZE * z);
                let id = Id::new(("card", &port.key));
                if self.map.fresh.remove(&port.key) && motion {
                    set_spring(&ctx, id, 150.);
                }
                let (off, _) = spring(&ctx, id, 0., motion, 210., 17.);
                let card = card.translate(vec2(off * z, 0.));
                seen.insert(port.key.clone(), (pos2(row.pos.x, y), d.id.name.clone()));
                let area = Rect::from_min_max(a - vec2(0., 24.) * z, card.max);
                let res = hit(ui, ("node", &port.key), area.intersect(r), &words);
                if res.clicked() {
                    picked = Some(port.key.clone())
                }
                let width = if heavy { 3. } else { 2. };
                q.line_segment([a, card.left_center()], Stroke::new(width * z, c));
                socket(q, socket_at, c, pal.card, port.type_c, true);
                let label = if slow && !d.failed() && port.type_c {
                    c
                } else if bad {
                    pal.warn
                } else {
                    pal.sub
                };
                cropped(q, label_at, &name, size(12.), 148. * z, bad, label);
                let lift = ease(&ctx, res.id.with("lift"), res.hovered(), motion, 0.14);
                let drop = Shadow {
                    offset: [0, (2. + 3. * lift) as i8],
                    blur: (8. + 8. * lift) as u8,
                    spread: 0,
                    color: Color32::from_black_alpha(if pal.dark { 90 } else { 30 }),
                };
                q.add(drop.as_shape(card, 12. * z));
                let edge = if selected {
                    Stroke::new(2.0_f32, pal.ink)
                } else if !needle.is_empty() && hit_search {
                    Stroke::new(2.0_f32, pal.brand)
                } else if bad {
                    Stroke::new(1.6_f32, ORANGE)
                } else {
                    Stroke::new(1.0_f32, pal.line)
                };
                q.rect(card, 12. * z, pal.card, edge, StrokeKind::Inside);
                let tile = Rect::from_center_size(
                    card.left_center() + vec2(24., 0.) * z,
                    Vec2::splat(27. * z),
                );
                q.rect_filled(tile, 7. * z, c.gamma_multiply(0.15));
                draw(q, of(d), tile.center(), 17. * z, 2., c);
                let hub = d.hub.as_ref().filter(|h| !h.ports.is_empty());
                let room = CARD_SIZE.x - if hub.is_some() { 78. } else { 56. };
                let tail =
                    d.id.volumes
                        .iter()
                        .map(|v| v.drive.as_str())
                        .chain(d.serial_port())
                        .collect::<Vec<_>>()
                        .join(" ");
                let tail_w = if tail.is_empty() {
                    0.
                } else {
                    galley(q, &tail, size(13.), true, pal.ink, 80. * z).size().x / z + 14.
                };
                let line = card.left_center() + vec2(46., -8.) * z;
                let w = (room - tail_w) * z;
                let w = cropped(q, line, &d.id.name, size(13.), w, true, pal.ink);
                if !tail.is_empty() {
                    let dot = line + vec2(w + 7. * z, 0.);
                    q.circle_filled(dot, 1.6 * z, pal.sub);
                    text(q, dot + vec2(7. * z, 0.), &tail, size(13.), true, pal.ink);
                }
                let note = if d.failed() {
                    l.t("does not work", "nie działa").to_owned()
                } else if d.limited() {
                    let can = l.t("can do", "potrafi");
                    format!("{}, {can} {}", d.speed.label(), d.max_speed.label())
                } else if let Some(h) = hub {
                    let ports = l.plural(
                        h.ports.len(),
                        ["port", "ports"],
                        ["port", "porty", "portów"],
                    );
                    format!("{} · {ports}", d.speed.label())
                } else if d.disk() {
                    format!(
                        "{} · {}",
                        d.speed.label(),
                        l.t("full speed", "pełna prędkość")
                    )
                } else {
                    d.speed.label().to_owned()
                };
                let c = if bad { pal.warn } else { pal.sub };
                let at_note = card.left_center() + vec2(46., 9.) * z;
                cropped(q, at_note, &note, size(12.), room * z, false, c);
                if let Some(h) = hub {
                    let folded = self.map.folded.contains(&port.key);
                    let knob = card.right_center() - vec2(20., 0.) * z;
                    let area = Rect::from_center_size(knob, Vec2::splat(24. * z));
                    let say = if folded {
                        l.t("Expand", "Rozwiń")
                    } else {
                        l.t("Fold", "Zwiń")
                    };
                    let res = hit(ui, ("fold", &port.key), area.intersect(r), say);
                    if res.clicked() {
                        fold = Some(port.key.clone())
                    }
                    if res.hovered() {
                        q.circle_filled(knob, 12. * z, pal.hover);
                    }
                    if folded {
                        let n = h.ports.iter().filter(|p| p.device.is_some()).count();
                        centered(q, knob, &format!("+{n}"), size(12.), true, pal.sub);
                    } else {
                        draw(q, Icon::Minus, knob, 13. * z, 2.2, pal.faint);
                    }
                }
            } else {
                let area = Rect::from_min_max(a - vec2(0., 20.) * z, a + vec2(210., 20.) * z);
                let res = hit(ui, ("node", &port.key), area.intersect(r), &words);
                if res.clicked() {
                    picked = Some(port.key.clone())
                }
                let glow = target.is_some();
                let c = if glow { pal.speed(Speed::Super) } else { c };
                let line = Stroke::new(1.6 * z, if glow { c } else { pal.faint });
                q.line_segment([a, socket_at.left_center()], line);
                if glow || selected {
                    let beat = if glow && motion && self.map.pulse.elapsed() < PULSE {
                        ctx.request_repaint_after(Duration::from_millis(33));
                        0.5 + 0.5 * (ctx.input(|i| i.time) * 2.4).sin() as f32
                    } else {
                        0.6
                    };
                    for i in 0..4 {
                        let grow = (2. + i as f32 * (1.5 + beat)) * z;
                        let c = c.gamma_multiply(0.2);
                        q.rect_filled(socket_at.expand(grow), (4. + grow).min(14.), c);
                    }
                }
                empty_socket(q, socket_at, c, pal.card);
                let state = if port.error.is_some() {
                    l.t("no access", "brak dostępu")
                } else if row.ports.len() > 1 {
                    l.t("free", "wolne")
                } else if port.usb3 {
                    l.t("free, USB 3", "wolny, USB 3")
                } else {
                    l.t("free", "wolny")
                };
                let fast = row.ports.len() > 1 && row.ports.iter().all(|p| p.usb3);
                let state = if fast {
                    format!("{state}, USB 3")
                } else {
                    state.into()
                };
                let c = if glow {
                    pal.speed_text(Speed::Super)
                } else {
                    pal.sub
                };
                let pos = a + vec2(66., 0.) * z;
                let label = format!("{name} · {state}");
                let bold = glow || selected;
                let w = cropped(q, pos, &label, size(12.), 400. * z, bold, c);
                if selected && !glow {
                    let y = pos.y + 10. * z;
                    q.hline(pos.x..=pos.x + w, y, Stroke::new(1.5_f32, pal.ink));
                }
            }
            if let Some(advice) = target
                && let Some(tip) = self.callout(advice)
            {
                let free = device.is_none();
                let dy = if free { -28. } else { 30. };
                let body = Rect::from_min_size(a + vec2(CARD + 12., dy) * z, vec2(284., 56.) * z);
                callouts.push(Callout {
                    drop: a + vec2(if free { 210. } else { CARD - 6. }, dy + 28.) * z,
                    body,
                    scale: z,
                    tip,
                    subject: advice.subject().into(),
                });
            }
        }
        self.map.seen = seen;
        self.map.ghosts.retain(|(pos, name, t)| {
            let t = t.elapsed().as_secs_f32() / 0.32;
            if t >= 1. || !motion {
                return false;
            }
            let mut q = p.clone();
            q.set_opacity(1. - t);
            let min = at(*pos) + vec2(CARD + 120. * t * t, -24.) * z;
            let card = Rect::from_min_size(min, CARD_SIZE * z);
            let line = Stroke::new(1.0_f32, pal.line);
            q.rect(card, 12. * z, pal.card, line, StrokeKind::Inside);
            let line = card.left_center() + vec2(46., -8.) * z;
            cropped(&q, line, name, size(13.), 170. * z, true, pal.ink);
            ctx.request_repaint();
            true
        });
        if let Some(k) = fold {
            if !self.map.folded.remove(&k) {
                self.map.folded.insert(k);
            }
        } else if let Some(k) = picked {
            self.select(&k)
        }
        // Enter jumps to the first match of a search.
        if !needle.is_empty() && ctx.input(|i| i.key_pressed(Key::Enter)) {
            let found = snap.ports().into_iter().find(|p| {
                p.device.as_ref().is_some_and(|d| {
                    let all = format!("{} {} {}", d.id.name, d.hardware_id(), self.port_name(p));
                    all.to_lowercase().contains(&needle)
                })
            });
            if let Some(k) = found.map(|p| p.key.clone()) {
                self.select(&k)
            }
        }
        self.legend(&p, r);
        callouts
    }
    fn zoom_at(&mut self, center: Vec2, by: f32) {
        let old = self.map.zoom;
        self.map.zoom = (old * by).clamp(0.3, 2.5);
        self.map.pan = center - (center - self.map.pan) * (self.map.zoom / old);
    }
    fn legend(&self, p: &Painter, r: Rect) {
        let (pal, l) = (self.pal, self.lang);
        let end = self.tools_rect(r).left() - 12.;
        let y = r.bottom() - 38.;
        let mut x = r.left() + 24.;
        let slower = l.t("slower than it can", "wolniej, niż potrafi");
        for (name, c) in [
            ("12 Mb/s", pal.speed(Speed::Full)),
            ("480 Mb/s", pal.speed(Speed::High)),
            ("5 Gb/s", pal.speed(Speed::Super)),
            ("10 Gb/s", pal.speed(Speed::Plus)),
            ("20 Gb/s", pal.speed(Speed::Dual)),
            (slower, ORANGE),
        ] {
            let w = galley(p, name, 12., false, pal.sub, 200.).size().x;
            if x + 30. + w > end {
                break;
            }
            p.hline(x..=x + 23., y, Stroke::new(3.0_f32, c));
            text(p, pos2(x + 31., y), name, 12., false, pal.sub);
            x += 31. + w + 20.;
        }
    }
    /// Panes above the map. The scene below has been captured by now.
    pub fn map_glass(&mut self, ui: &mut Ui, r: Rect, callouts: Vec<Callout>, busy: bool) {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().with_clip_rect(r);
        for c in &callouts {
            let z = c.scale;
            let drop = Rect::from_center_size(c.drop, vec2(20., 18.) * z);
            let blobs = [Blob::pane(c.body, 26. * z), Blob::pane(drop, 9. * z)];
            self.pour(&p, &blobs, 10. * z, 22. * z);
            let w = c.body.width() - 44. * z;
            let size = |s: f32| (s * z * 2.).round() * 0.5;
            let left = c.body.left_center() + vec2(24. * z, 0.);
            let up = vec2(0., 9. * z);
            cropped(&p, left - up, &c.tip.title, size(13.5), w, true, pal.ink);
            cropped(&p, left + up, &c.tip.body, size(12.), w, false, pal.sub);
            if hit(
                ui,
                ("callout", &c.subject),
                c.body.intersect(r),
                &c.tip.title,
            )
            .clicked()
            {
                self.select(&c.subject)
            }
        }
        if self.map.lens {
            self.capture(ui, 2, &[r]);
            self.lens(ui, r, busy);
        }
        let tools = self.tools_rect(r);
        let mut blobs = vec![Blob::pane(tools, 23.)];
        let filter = self.filter_rect(r);
        if self.map.filters {
            let neck = pos2(tools.left() + 64., tools.top() - 6.);
            blobs.push(Blob::pane(filter, 24.));
            blobs.push(Blob::pane(
                Rect::from_center_size(neck, vec2(26., 30.)),
                13.,
            ));
        }
        self.pour(&p, &blobs, 11., 22.);
        ui.interact(tools, Id::new("tools"), Sense::click_and_drag());
        for (i, (icon, en, polish)) in TOOLS.into_iter().enumerate() {
            let at = rect(
                tools.left() + 7. + i as f32 * 38.,
                tools.top() + 4.,
                38.,
                38.,
            );
            let on = match icon {
                Icon::Lens => self.map.lens,
                Icon::Filter => {
                    self.map.filters || self.map.empty_hidden || self.map.disks || self.map.internal
                }
                Icon::Advice => self.assistant_open(),
                _ => false,
            };
            let clicked = icon_button(ui, icon, at, l.t(en, polish), on, pal).clicked();
            if icon == Icon::Advice && !on && !self.advice.is_empty() {
                let c = at.center() + vec2(9., -9.);
                p.circle_filled(c, 7.5, ORANGE);
                let n = self.advice.len().min(9).to_string();
                centered(&p, c, &n, 10.5, true, Color32::WHITE);
            }
            if !clicked {
                continue;
            }
            let middle = r.size() * 0.5;
            match icon {
                Icon::Advice => {
                    self.map.quiet = on;
                    self.select.clear();
                }
                Icon::Filter => self.map.filters = !self.map.filters,
                Icon::Minus => self.zoom_at(middle, 1. / 1.2),
                Icon::Plus => self.zoom_at(middle, 1.2),
                Icon::Fit => self.map.fit = true,
                Icon::Lens if self.finish() == Finish::Flat => self.say(l.t(
                    "The lens needs the glass effect. Turn it on in Settings.",
                    "Lupa wymaga efektu szkła. Włącz go w ustawieniach.",
                )),
                Icon::Lens => self.map.lens = !self.map.lens,
                _ => {
                    self.map.fit = true;
                    let _ = self.req.send(Request::Refresh);
                }
            }
        }
        if self.map.filters {
            ui.interact(filter, Id::new("filters"), Sense::click_and_drag());
            let mut at = filter.min + vec2(20., 30.);
            for (on, name) in [
                (&mut self.map.disks, l.t("Storage only", "Tylko nośniki")),
                (
                    &mut self.map.empty_hidden,
                    l.t("Hide free ports", "Ukryj wolne porty"),
                ),
                (
                    &mut self.map.internal,
                    l.t("Show built-in devices", "Pokaż wbudowane"),
                ),
            ] {
                if toggle(ui, at, on, name, pal) {
                    self.map.fit = true
                }
                at.y += 34.;
            }
        }
        if let Some(pane) = self.inspector_rect(r) {
            let id = Id::new("inspector-in");
            if ctx
                .data(|d| d.get_temp::<u64>(id.with("open")))
                .unwrap_or_default()
                + 1
                < ctx.cumulative_frame_nr()
            {
                set_spring(
                    &ctx,
                    id,
                    if ctx.cumulative_frame_nr() > 5 {
                        60.
                    } else {
                        0.
                    },
                );
            }
            let frame = ctx.cumulative_frame_nr();
            ctx.data_mut(|d| d.insert_temp(id.with("open"), frame));
            let (off, _) = spring(&ctx, id, 0., self.motion(), 320., 27.);
            let pane = pane.translate(vec2(off, 0.));
            self.pour(&p, &[Blob::pane(pane, 32.)], 24., 1.);
            ui.interact(pane, Id::new("inspector"), Sense::click_and_drag());
            self.inspector(ui, pane.shrink2(vec2(32., 28.)));
        }
    }
    /// A round lens at the pointer with its strength in a droplet.
    pub fn lens(&self, ui: &Ui, r: Rect, busy: bool) {
        let ctx = ui.ctx();
        let id = Id::new("lens");
        let last = ctx.data(|d| d.get_temp::<Pos2>(id)).unwrap_or(r.center());
        let over = |m: &Pos2| r.contains(*m) && !busy && m.y > 76.;
        let blocked =
            |m: &Pos2| self.page == Page::Map && self.map_panes(r).iter().any(|g| g.contains(*m));
        let target = ctx
            .pointer_hover_pos()
            .filter(|m| over(m) && !blocked(m))
            .unwrap_or(last);
        ctx.data_mut(|d| d.insert_temp(id, target));
        let motion = self.motion();
        let x = spring(ctx, id.with("x"), target.x, motion, 900., 46.);
        let y = spring(ctx, id.with("y"), target.y, motion, 900., 46.);
        let c = pos2(x.0, y.0);
        // The droplet trails behind a moving lens.
        let lag = vec2(x.1, y.1) * -0.012;
        let lag = lag * (14. / lag.length().max(14.));
        let small = c + vec2(66., 66.) + lag;
        let blobs = [
            Blob::lens(c, 74.),
            Blob::pane(Rect::from_center_size(small, Vec2::splat(38.)), 19.),
        ];
        let look = Look {
            level: 2,
            ..self.look(26., 20.)
        };
        pour(
            ui.painter(),
            self.engine.as_ref(),
            self.finish(),
            &blobs,
            &look,
        );
        centered(ui.painter(), small, "2×", 12., true, self.pal.ink);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn columns_never_overlap() {
        // Every port of a hub carries another hub, three levels deep.
        fn tree(levels: usize, key: &str) -> Hub {
            let ports = (1..=3)
                .map(|number| {
                    let key = format!("{key}.{number}");
                    let hub = (levels > 0).then(|| tree(levels - 1, &key));
                    Port {
                        number,
                        device: Some(usb_core::Device {
                            hub,
                            ..Default::default()
                        }),
                        key,
                        ..Default::default()
                    }
                })
                .collect();
            Hub {
                ports,
                ..Default::default()
            }
        }
        let s = Snapshot {
            roots: vec![tree(3, "a"), tree(1, "b")],
            ..Default::default()
        };
        let map = MapState::default();
        let rules = Rules {
            map: &map,
            expert: true,
            targets: HashSet::new(),
        };
        let plan = Plan::new(&s, &rules);
        assert_eq!(plan.rows.len(), s.ports().len());
        let mut rows: Vec<_> = plan.rows.iter().map(|r| (r.pos.x, r.pos.y)).collect();
        rows.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for w in rows.windows(2) {
            assert!(w[0].0 != w[1].0 || w[1].1 - w[0].1 >= PITCH - 0.1, "{w:?}");
        }
    }
    #[test]
    fn free_sockets_collapse_except_the_suggested_one() {
        let ports = (1..=6)
            .map(|number| Port {
                number,
                key: number.to_string(),
                ..Default::default()
            })
            .collect();
        let hub = Hub {
            ports,
            ..Default::default()
        };
        let map = MapState::default();
        let mut rules = Rules {
            map: &map,
            expert: false,
            targets: ["3"].into(),
        };
        let rows = |r: &Rules| r.rows(&hub).iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(rows(&rules), [2, 1, 3]);
        rules.expert = true;
        assert_eq!(rows(&rules), [1; 6]);
    }
}
