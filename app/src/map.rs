//! The map: controllers and hubs are slabs of glass with sockets in them, the
//! cables between them are tubes. A tube is as wide as the device can go and
//! filled as far as the link does, so a slow connection is visible at a glance.
use crate::{art::*, glass::*, icons::*, theme::*, widgets::*, window::TOP, *};
use egui::{epaint::CubicBezierShape, *};
use usb_core::{Device, Hub, Port, Speed};

/// Height of a socket row, and of a slab above and below its rows.
const PITCH: f32 = 44.;
const HEAD: f32 = 62.;
const FOOT: f32 = 10.;
const SLAB: f32 = 216.;
/// From one column of slabs to the next.
const NEXT: f32 = 356.;
/// A device at the end of its cable, and a bubble with advice.
const ITEM: Vec2 = vec2(252., 56.);
const NOTE: Vec2 = vec2(268., 56.);
const GAP: f32 = 16.;
/// Between controllers that stand side by side.
const ASIDE: f32 = 64.;

struct Row<'a> {
    /// More than one entry stands for a run of free sockets.
    ports: Vec<&'a Port>,
    /// Middle of the socket's row at the left edge of its slab.
    pos: Pos2,
}
struct Slab<'a> {
    hub: &'a Hub,
    /// The port and device this hub is, unless it is a controller.
    port: Option<(&'a Port, &'a Device)>,
    root: usize,
    rect: Rect,
    rows: Vec<Row<'a>>,
}
/// What a cable leads to in the next column.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Device,
    Hub,
    Advice,
}
struct Cable<'a> {
    port: &'a Port,
    end: End,
    /// Socket and far end. Advice about a taken socket hangs without a cable.
    from: Option<Pos2>,
    to: Pos2,
}
/// The suggested port pulses only briefly. An idle window must not redraw.
pub const PULSE: Duration = Duration::from_secs(6);

#[derive(Default)]
struct Plan<'a> {
    slabs: Vec<Slab<'a>>,
    cables: Vec<Cable<'a>>,
    size: Vec2,
}
struct Rules<'a> {
    map: &'a MapState,
    expert: bool,
    targets: HashSet<&'a str>,
}
/// Whether two free sockets can share a row.
fn alike(a: &Port, b: &Port) -> bool {
    (a.type_c, a.usb3, a.usb4) == (b.type_c, b.usb3, b.usb4)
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
                Some(last) if run && plain && alike(last[0], p) => last.push(p),
                _ => out.push(vec![p]),
            }
            run = plain;
        }
        out
    }
    /// Rows of a hub that is drawn as a slab. A folded one has none.
    fn inside<'a>(&self, port: &'a Port) -> Option<(&'a Hub, Vec<Vec<&'a Port>>)> {
        let hub = port.device.as_ref()?.hub.as_ref()?;
        let folded = self.map.folded.contains(&port.key);
        Some((hub, if folded { vec![] } else { self.rows(hub) }))
    }
}
fn tall(rows: usize) -> f32 {
    if rows == 0 {
        HEAD
    } else {
        HEAD + rows as f32 * PITCH + FOOT
    }
}
impl End {
    fn width(self) -> f32 {
        match self {
            End::Device => ITEM.x,
            End::Advice => NOTE.x,
            End::Hub => SLAB,
        }
    }
}
impl<'a> Plan<'a> {
    /// `room` is what the window has for the map.
    fn new(s: &'a Snapshot, rules: &Rules, room: Vec2) -> Self {
        let mut plan = Self::default();
        let mut y = 0.;
        // Where each controller starts: its height, first slab and first cable.
        let mut starts = Vec::new();
        for (i, h) in s.roots.iter().enumerate() {
            let rows = rules.rows(h);
            if rows.is_empty() && rules.map.disks {
                continue;
            }
            starts.push((y, plan.slabs.len(), plan.cables.len()));
            let mut free = vec![y; 12];
            plan.hub(h, None, i, rows, rules, 0, y, &mut free);
            y = free.iter().copied().fold(y, f32::max) + GAP;
        }
        plan.size.y = (y - GAP * 2.).max(60.);
        plan.fold(&starts, room);
        plan
    }
    /// Moves the lower controllers next to the upper ones where that lets the
    /// map be larger.
    fn fold(&mut self, starts: &[(f32, usize, usize)], room: Vec2) {
        let zoom = |size: Vec2| (room / size).min_elem().min(1.);
        let width = |plan: &Self, slabs: std::ops::Range<usize>, cables: std::ops::Range<usize>| {
            let slabs = plan.slabs[slabs].iter().map(|s| s.rect.right());
            let ends = plan.cables[cables].iter().map(|c| c.to.x + c.end.width());
            slabs.chain(ends).fold(0., f32::max)
        };
        let splits = starts.iter().skip(1).map(|&(y, slab, cable)| {
            let left = width(self, 0..slab, 0..cable) + ASIDE;
            let right = width(self, slab..self.slabs.len(), cable..self.cables.len());
            let size = vec2(left + right, (y - GAP * 2.).max(self.size.y - y));
            (size, vec2(left, -y), slab, cable)
        });
        let best = splits.max_by(|a, b| zoom(a.0).total_cmp(&zoom(b.0)));
        let Some((size, by, slab, cable)) = best else {
            return;
        };
        if zoom(size) < zoom(self.size) * 1.08 {
            return;
        }
        self.size = size;
        for s in &mut self.slabs[slab..] {
            s.rect = s.rect.translate(by);
            s.rows.iter_mut().for_each(|r| r.pos += by);
        }
        for c in &mut self.cables[cable..] {
            c.to += by;
            c.from = c.from.map(|f| f + by);
        }
    }
    /// `free` is the first unused height of every column.
    #[allow(clippy::too_many_arguments)]
    fn hub(
        &mut self,
        hub: &'a Hub,
        port: Option<(&'a Port, &'a Device)>,
        root: usize,
        rows: Vec<Vec<&'a Port>>,
        rules: &Rules,
        depth: usize,
        top: f32,
        free: &mut Vec<f32>,
    ) {
        let x = depth as f32 * NEXT;
        let body = rect(x, top, SLAB, tall(rows.len()));
        free[depth] = free[depth].max(body.bottom() + GAP);
        self.size.x = self.size.x.max(body.right());
        let last = depth + 1 == free.len();
        let next = depth + 1;
        let mut ends = Vec::new();
        for (i, ports) in rows.iter().enumerate() {
            let y = top + HEAD + (i as f32 + 0.5) * PITCH;
            let from = pos2(body.right(), y);
            let p = ports[0];
            if p.device.is_some() && !last {
                match rules.inside(p) {
                    Some((_, r)) => ends.push((p, End::Hub, Some(from), tall(r.len()), HEAD * 0.5)),
                    None => ends.push((p, End::Device, Some(from), ITEM.y, ITEM.y * 0.5)),
                }
            }
            if rules.targets.contains(p.key.as_str()) && !last {
                let from = p.device.is_none().then_some(from);
                ends.push((p, End::Advice, from, NOTE.y, NOTE.y * 0.5));
            }
        }
        // Every end wants to be level with its socket. Where they need more room
        // than the sockets, the fan opens to both sides.
        let place = |lift: f32| {
            let mut y = free.get(next).copied().unwrap_or(top);
            let mut late = 0_f32;
            let mut tops = Vec::new();
            for (_, _, from, h, anchor) in &ends {
                let want = from.map_or(y, |f| f.y - anchor - lift);
                let at = want.max(y);
                late = late.max(at - want);
                tops.push(at);
                y = at + h + if *h > ITEM.y { GAP } else { 4. };
            }
            (tops, late)
        };
        let (_, late) = place(0.);
        let (tops, _) = place(late * 0.5);
        self.slabs.push(Slab {
            hub,
            port,
            root,
            rect: body,
            rows: rows
                .into_iter()
                .enumerate()
                .map(|(i, ports)| Row {
                    ports,
                    pos: pos2(x, top + HEAD + (i as f32 + 0.5) * PITCH),
                })
                .collect(),
        });
        for ((port, end, from, h, anchor), y) in ends.into_iter().zip(tops) {
            let left = x + NEXT;
            self.cables.push(Cable {
                port,
                end,
                from,
                to: pos2(left, y + anchor),
            });
            free[next] = y + h + GAP;
            self.size.x = self.size.x.max(left + end.width());
            if let (End::Hub, Some(d), Some((sub, rows))) =
                (end, port.device.as_ref(), rules.inside(port))
            {
                self.hub(sub, Some((port, d)), root, rows, rules, next, y, free);
            }
        }
    }
    /// The area of a port and what is plugged into it.
    fn find(&self, key: &str) -> Option<Rect> {
        let rows = self.slabs.iter().flat_map(|s| &s.rows);
        let row = rows
            .filter(|w| w.ports.iter().any(|p| p.key == key))
            .map(|w| Rect::from_min_size(w.pos - vec2(0., PITCH * 0.5), vec2(SLAB, PITCH)))
            .next()?;
        let end = self.cables.iter().find(|c| c.port.key == key);
        Some(end.map_or(row, |c| {
            row.union(Rect::from_min_size(c.to - vec2(0., ITEM.y * 0.5), ITEM))
        }))
    }
}
pub const INSPECTOR: f32 = 344.;
/// Panes at the side have almost square corners, like the slabs.
pub const CORNER: f32 = 13.;
const TOOLS: [(Icon, &str, &str); 7] = [
    (Icon::Advice, "Port assistant", "Asystent portów"),
    (Icon::Filter, "View", "Widok"),
    (Icon::Minus, "Zoom out", "Pomniejsz"),
    (Icon::Plus, "Zoom in", "Powiększ"),
    (Icon::Fit, "Fit to window", "Dopasuj do okna"),
    (Icon::Lens, "Magnifier", "Lupa"),
    (Icon::Refresh, "Refresh", "Odśwież"),
];
/// A cable with some slack between a socket and a device.
fn slack(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let bend = vec2((b.x - a.x) * 0.55, 0.);
    CubicBezierShape::from_points_stroke(
        [a, a + bend, b - bend, b],
        false,
        Color32::TRANSPARENT,
        Stroke::NONE,
    )
    .flatten(Some(0.15))
}
impl App {
    pub fn assistant_open(&self) -> bool {
        self.select.is_empty() && !self.map.quiet && self.snap.generation > 0
    }
    pub fn inspector_rect(&self, r: Rect) -> Option<Rect> {
        let open = !self.select.is_empty() || self.assistant_open();
        open.then(|| {
            Rect::from_min_max(
                pos2(r.right() - 20. - INSPECTOR, r.top() + TOP),
                r.max - vec2(20., 20.),
            )
        })
    }
    fn tools_rect(&self, r: Rect) -> Rect {
        let right = self.inspector_rect(r).map_or(r.right(), |i| i.left()) - 20.;
        let w = TOOLS.len() as f32 * 38. + 14.;
        rect(right - w, r.bottom() - 66., w, 46.)
    }
    fn filter_rect(&self, r: Rect) -> Rect {
        let t = self.tools_rect(r);
        rect(t.left(), t.top() - 176., 286., 162.)
    }
    pub fn map_panes(&self, r: Rect) -> Vec<Rect> {
        let mut v = vec![self.tools_rect(r)];
        v.extend(self.inspector_rect(r));
        if self.map.filters {
            v.push(self.filter_rect(r))
        }
        v
    }
    /// Pan, zoom and selection by clicking on nothing. Returns the free area.
    fn map_moves(&mut self, ui: &mut Ui, r: Rect, plan: &Plan, busy: bool) {
        let ctx = ui.ctx().clone();
        let open = self.map_open(r);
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
            self.map.zoom = z.clamp(0.72, 1.);
            self.map.pan = open.min - r.min;
            self.map.fit = false;
            self.map.reveal = true;
        }
        if std::mem::take(&mut self.map.reveal)
            && let Some(area) = plan.find(&self.select)
        {
            let z = self.map.zoom;
            let min = r.min + self.map.pan;
            let seen =
                Rect::from_min_max(min + area.min.to_vec2() * z, min + area.max.to_vec2() * z);
            let shift = |a: f32, b: f32, from: f32, to: f32| {
                if a < from {
                    from - a
                } else {
                    (to - b).min(0.).max(from - a)
                }
            };
            self.map.pan += vec2(
                shift(seen.left(), seen.right(), open.left(), open.right()),
                shift(seen.top(), seen.bottom(), open.top(), open.bottom()),
            );
        }
        let pointer = ctx.pointer_hover_pos().filter(|_| !busy);
        let free = |m: &Pos2| {
            r.contains(*m) && m.y > TOP && !self.map_panes(r).iter().any(|g| g.contains(*m))
        };
        if let Some(m) = pointer.filter(free) {
            let (wheel, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            self.zoom_at(m - r.min, (wheel * 0.003).exp() * pinch);
        }
    }
    fn map_open(&self, r: Rect) -> Rect {
        Rect::from_min_max(
            r.min + vec2(28., TOP),
            pos2(
                self.inspector_rect(r).map_or(r.right(), |i| i.left()) - 24.,
                r.bottom() - 84.,
            ),
        )
    }
    /// Slabs, sockets, cables and devices.
    pub fn map_view(&mut self, ui: &mut Ui, r: Rect, busy: bool) {
        let (l, pal, snap) = (self.lang, self.pal, self.snap.clone());
        let ctx = ui.ctx().clone();
        let p = ui.painter().with_clip_rect(r);
        self.map.mark = None;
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
            let c = self.map_open(r).center();
            centered(&p, c, title, 20., true, pal.ink);
            centered(&p, c + vec2(0., 28.), body, 13.5, false, pal.sub);
            return;
        }
        let advice = self.advice.clone();
        let targets = advice.iter().filter_map(|a| a.target()).collect();
        let state = std::mem::take(&mut self.map);
        let rules = Rules {
            map: &state,
            expert: self.settings.expert,
            targets,
        };
        // Without a look at the pane on the right, or the map would jump
        // whenever that opens.
        let side = vec2(28. + 24. + 20. + INSPECTOR, TOP + 84.);
        let plan = Plan::new(&snap, &rules, r.size() - side);
        self.map = state;
        self.map_moves(ui, r, &plan, busy);
        let z = self.map.zoom;
        let origin = r.min + self.map.pan;
        let at = |v: Pos2| origin + v.to_vec2() * z;
        let zoomed = |v: Rect| Rect::from_min_max(at(v.min), at(v.max));
        self.map.mark = plan.find(&self.select).map(zoomed);
        let size = |s: f32| (s * z * 2.).round() * 0.5;
        let motion = self.motion();
        // Everything glides to a new place when something above it appears.
        let glide = |key: &str, y: f32| {
            let id = Id::new(("glide", key));
            spring(&ctx, id, y, motion, 260., 26.).0
        };
        let fresh = std::mem::take(&mut self.map.fresh);
        let needle = self.search.trim().to_lowercase();
        let speed_of = |d: &Device| (gauge(d.speed), gauge(d.max_speed.max(d.speed)) + 4.);
        let failing = |p: &Port| {
            p.error.is_some()
                || p.device.as_ref().is_some_and(|d| d.failed())
                || advice.iter().any(|a| a.subject() == p.key)
        };
        let color = |p: &Port| match &p.device {
            _ if failing(p) => ORANGE,
            Some(d) => pal.speed(d.speed),
            None if p.usb3 => pal.speed(Speed::Super),
            None => pal.faint,
        };
        let target = |p: &Port| {
            let key = Some(p.key.as_str());
            advice.iter().find(|a| a.target() == key)
        };
        let said: HashMap<&str, String> = snap
            .ports()
            .into_iter()
            .map(|port| {
                let name = self.port_name(port);
                let s = match &port.device {
                    Some(d) => format!(
                        "{name} {} {} {} {} {}",
                        d.id.name,
                        d.hardware_id(),
                        l.kind(d.kind()),
                        d.id.manufacturer,
                        self.whereabouts(port, d),
                    ),
                    None => format!("{name} {}", l.t("free", "wolny")),
                };
                (port.key.as_str(), s.to_lowercase())
            })
            .collect();
        let words = |port: &Port| said.get(port.key.as_str()).map_or("", String::as_str);
        let faded = |port: &Port| {
            let mut q = p.clone();
            if !needle.is_empty() && !words(port).contains(&needle) {
                q.set_opacity(0.22)
            }
            q
        };
        // How far each slab is from its place, by the key of its hub.
        let off: HashMap<&str, f32> = plan
            .slabs
            .iter()
            .map(|s| {
                let key = s.port.map_or(s.hub.path.as_str(), |p| p.0.key.as_str());
                (key, glide(key, s.rect.top()) - s.rect.top())
            })
            .collect();
        let shift = |s: &Slab| {
            let key = s.port.map_or(s.hub.path.as_str(), |p| p.0.key.as_str());
            vec2(0., off.get(key).copied().unwrap_or_default())
        };
        let owner: HashMap<&str, Vec2> = plan
            .slabs
            .iter()
            .flat_map(|s| s.rows.iter().map(|w| (w.ports[0].key.as_str(), shift(s))))
            .collect();
        // Cables first, so that the glass of the slabs lies on top of them.
        let mut ends = Vec::new();
        for c in &plan.cables {
            let key = &c.port.key;
            let mut to = c.to;
            match c.end {
                End::Hub => to.y += off.get(key.as_str()).copied().unwrap_or_default(),
                End::Device => to.y = glide(key, to.y),
                End::Advice => to.y = glide(&format!("{key} advice"), to.y),
            }
            let id = Id::new(("arrive", key));
            if c.end != End::Advice && fresh.contains(key) && motion {
                set_spring(&ctx, id, 130.);
            }
            let arrive = spring(&ctx, id, 0., motion, 210., 17.).0;
            to.x += if c.end == End::Device { arrive } else { 0. };
            ends.push(to);
            let Some(from) = c.from else { continue };
            let from = from + owner.get(key.as_str()).copied().unwrap_or_default();
            let q = faded(c.port);
            let ink = color(c.port);
            // Ends a little under the glass on both sides.
            let (a, b) = (at(from - vec2(14., 0.)), at(to + vec2(8., 0.)));
            let path = slack(a, b);
            if let (Some(d), true) = (&c.port.device, c.end != End::Advice) {
                let (core, wide) = speed_of(d);
                let core = if d.failed() { 0. } else { core };
                tube(&q, &path, wide * z, core * z, ink, pal);
            } else {
                let beat = if motion && self.map.pulse.elapsed() < PULSE {
                    ctx.request_repaint_after(Duration::from_millis(66));
                    0.5 + 0.5 * (ctx.input(|i| i.time) * 2.4).sin() as f32
                } else {
                    0.35
                };
                let wide = gauge(Speed::Super) + 4.;
                let c = pal.speed(Speed::Super);
                let core = (wide - 4.) * z;
                tube(
                    &q,
                    &path,
                    wide * z,
                    core,
                    c.gamma_multiply(0.12 + 0.4 * beat),
                    pal,
                );
            }
        }
        // The chosen device lies under a drop of glass that flows to the next one.
        let chosen = plan
            .cables
            .iter()
            .zip(&ends)
            .find(|(c, _)| c.port.key == self.select && c.end == End::Device);
        let drop = chosen.map(|(_, to)| {
            let id = Id::new("chosen");
            if ctx.data(|d| d.get_temp::<bool>(id)) != Some(true) {
                set_spring(&ctx, id.with("x"), to.x);
                set_spring(&ctx, id.with("y"), to.y);
            }
            let x = spring(&ctx, id.with("x"), to.x, motion, 300., 26.);
            let y = spring(&ctx, id.with("y"), to.y, motion, 300., 26.);
            let long = (y.1.abs() * 0.03).min(26.);
            let c = pos2(x.0 + ITEM.x * 0.5 - 4., y.0);
            zoomed(Rect::from_center_size(
                c,
                ITEM + vec2(-long * 0.4, long - 4.),
            ))
        });
        ctx.data_mut(|d| d.insert_temp(Id::new("chosen"), drop.is_some()));
        let notes: Vec<(&Cable, Rect)> = plan
            .cables
            .iter()
            .zip(&ends)
            .filter(|(c, _)| c.end == End::Advice)
            .map(|(c, to)| {
                let at = Rect::from_min_size(*to - vec2(0., NOTE.y * 0.5), NOTE);
                (c, zoomed(at))
            })
            .collect();
        let mut glass: Vec<Blob> = plan
            .slabs
            .iter()
            .map(|s| Blob::pane(zoomed(s.rect.translate(shift(s))), CORNER * z))
            .collect();
        glass.extend(notes.iter().map(|n| Blob::pane(n.1, 20. * z)));
        glass.extend(drop.map(|d| Blob::pane(d, CORNER * z)));
        glass.retain(|b| b.rect.expand(40.).intersects(r));
        let regions: Vec<Rect> = glass.iter().map(|b| b.rect).collect();
        self.capture(ui, 0, &regions);
        let look = Look {
            level: 0,
            ..self.look(14. * z, 1.)
        };
        for b in glass {
            pour(&p, self.engine.as_ref(), self.finish(), &[b], &look)
        }
        let mut picked = None;
        let mut fold = None;
        let mut seen = HashMap::new();
        for s in &plan.slabs {
            let body = s.rect.translate(shift(s));
            let head = body.min + vec2(18., 0.);
            let mut title = self.root_name(s.hub, s.root);
            let mut q = p.clone();
            let mut ink = pal.sub;
            let on = s.port.is_some_and(|(port, _)| port.key == self.select);
            if let Some((port, d)) = s.port {
                q = faded(port);
                let area = zoomed(Rect::from_min_size(body.min, vec2(SLAB, HEAD)));
                let res = hit(ui, ("node", &port.key), area.intersect(r), words(port));
                if res.clicked() {
                    picked = Some(port.key.clone())
                }
                title = (d.id.name.clone(), self.state(d));
                if failing(port) {
                    ink = pal.warn
                }
            } else {
                title.1 = title.1.split(" · ").next().unwrap_or_default().to_owned();
                if self.settings.expert && !s.hub.name.is_empty() {
                    title.1 = s.hub.name.clone();
                }
                if let Some(code) = s.hub.error {
                    let e = l.t("no access", "brak dostępu");
                    title.1 = format!("{}, {e} ({code})", title.1);
                    ink = pal.warn;
                }
            }
            if on {
                let edge = Stroke::new(2.0_f32, pal.ink);
                q.rect_stroke(zoomed(body), CORNER * z, edge, StrokeKind::Inside);
            }
            let inner = s.port.and_then(|(_, d)| d.hub.as_ref());
            let inner = inner.filter(|h| !h.ports.is_empty());
            let room = (SLAB - if inner.is_some() { 66. } else { 34. }) * z;
            let line = at(head + vec2(0., 23.));
            cropped(&q, line, &title.0, size(15.), room, true, pal.ink);
            let line = at(head + vec2(0., 41.));
            cropped(&q, line, &title.1, size(12.), room, false, ink);
            if let (Some(h), Some((port, _))) = (inner, s.port) {
                let folded = self.map.folded.contains(&port.key);
                let knob = at(body.right_top() + vec2(-26., HEAD * 0.5));
                let area = Rect::from_center_size(knob, Vec2::splat(28. * z));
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
                    q.rect_filled(area, 8. * z, pal.hover);
                }
                if folded {
                    let n = h.ports.iter().filter(|p| p.device.is_some()).count();
                    centered(&q, knob, &format!("+{n}"), size(12.5), true, pal.ink);
                } else {
                    draw(&q, Icon::Minus, knob, 14. * z, 2.2, pal.sub);
                }
            }
            for row in &s.rows {
                let port = row.ports[0];
                let a = row.pos + shift(s);
                let area = Rect::from_min_size(a - vec2(-6., 19.), vec2(SLAB - 12., 38.));
                let q = faded(port);
                let name = match row.ports.len() {
                    1 => self.port_name(port),
                    n => {
                        let kind = match (port.usb4, port.type_c) {
                            (true, _) => "USB4",
                            (_, true) => "USB-C",
                            _ => l.t("Ports", "Porty"),
                        };
                        format!("{kind} {}–{}", port.number, row.ports[n - 1].number)
                    }
                };
                let res = hit(ui, ("port", &port.key), zoomed(area).intersect(r), &name);
                if res.clicked() {
                    picked = Some(port.key.clone())
                }
                let on = self.select == port.key;
                if on || res.hovered() {
                    let c = if on { pal.raised() } else { pal.hover };
                    q.rect_filled(zoomed(area), 8. * z, c);
                }
                let socket_at = Rect::from_center_size(a + vec2(SLAB - 39., 0.), vec2(46., 20.));
                let free = port.device.is_none();
                let plugged = if free {
                    Plugged::Nothing(row.ports.iter().all(|p| p.usb3))
                } else {
                    Plugged::Plug(color(port))
                };
                socket(&q, zoomed(socket_at), plugged, self.form(port), pal);
                let (number, label) = name.split_once(", ").unwrap_or((&name, ""));
                let state = if port.error.is_some() {
                    l.t("no access", "brak dostępu")
                } else if !free {
                    ""
                } else if row.ports.len() > 1 {
                    l.t("free", "wolne")
                } else {
                    l.t("free", "wolny")
                };
                let bold = !free;
                let c = if failing(port) { pal.warn } else { pal.ink };
                let line = at(a + vec2(18., 0.));
                let w = text(&q, line, number, size(13.), bold, c) + 7. * z;
                let label = match (label.is_empty(), state.is_empty()) {
                    (true, _) => state.to_owned(),
                    (_, true) => label.to_owned(),
                    _ => format!("{label}, {state}"),
                };
                let room = (SLAB - 86.) * z - w;
                let at = line + vec2(w, 0.);
                cropped(&q, at, &label, size(12.5), room, false, pal.sub);
            }
        }
        for (c, to) in plan.cables.iter().zip(&ends) {
            let (port, Some(d), true) = (c.port, &c.port.device, c.end == End::Device) else {
                continue;
            };
            seen.insert(port.key.clone(), (*to, d.id.name.clone()));
            let q = faded(port);
            let area = zoomed(Rect::from_min_size(
                *to - vec2(4., 26.),
                ITEM - vec2(0., 4.),
            ));
            let res = hit(ui, ("node", &port.key), area.intersect(r), words(port));
            if res.clicked() {
                picked = Some(port.key.clone())
            }
            let on = self.select == port.key;
            if res.hovered() && !on {
                q.rect_filled(area, CORNER * z, pal.hover);
            }
            let bad = failing(port);
            let found = !needle.is_empty() && words(port).contains(&needle);
            if found {
                let edge = Stroke::new(2.0_f32, pal.brand);
                q.rect_stroke(area, CORNER * z, edge, StrokeKind::Inside);
            }
            // The cable ends in the device itself.
            device(&q, d, at(*to + vec2(33., -1.)), 74. * z);
            // A drive has a third line, for its free space.
            let space = d.id.space();
            let up = if space.is_some() { 7. } else { 0. };
            let line = at(*to + vec2(72., -9. - up));
            let tail: Vec<&str> =
                d.id.volumes
                    .iter()
                    .map(|v| v.drive.as_str())
                    .chain(d.serial_port())
                    .collect();
            let tail = tail.join(" ");
            let own = if tail.is_empty() {
                0.
            } else {
                galley(&q, &tail, size(14.), false, pal.sub, 90. * z)
                    .size()
                    .x
                    + 8. * z
            };
            let room = (ITEM.x - 82.) * z - own;
            let w = cropped(&q, line, &d.id.name, size(14.5), room, true, pal.ink);
            if !tail.is_empty() {
                let at = line + vec2(w + 8. * z, 0.);
                cropped(&q, at, &tail, size(14.), 90. * z, false, pal.sub);
            }
            let c = if bad { pal.warn } else { pal.sub };
            let line = at(*to + vec2(72., 9. - up * 1.15));
            let room = (ITEM.x - 82.) * z;
            cropped(&q, line, &self.state(d), size(12.5), room, false, c);
            if let Some(space) = space {
                let line = at(*to + vec2(72., 16.));
                let bar = rect(line.x, line.y - 2.5 * z, 56. * z, 5. * z);
                fullness(&q, bar, space, pal);
                let s = format!("{} {}", l.t("free", "wolne"), l.size(space[0]));
                let room = room - 64. * z;
                let line = line + vec2(64. * z, 0.);
                cropped(&q, line, &s, size(12.), room, false, pal.sub);
            }
        }
        for (c, body) in notes {
            let Some(advice) = target(c.port) else {
                continue;
            };
            let Some(tip) = self.callout(advice) else {
                continue;
            };
            let w = body.width() - 36. * z;
            let left = body.left_center() + vec2(20. * z, 0.);
            let up = vec2(0., 9. * z);
            cropped(&p, left - up, &tip.title, size(13.5), w, true, pal.ink);
            cropped(&p, left + up, &tip.body, size(12.), w, false, pal.sub);
            let id = ("callout", advice.subject());
            if hit(ui, id, body.intersect(r), &tip.title).clicked() {
                picked = Some(advice.subject().to_owned())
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
            let line = at(*pos + vec2(56. + 120. * t * t, -9.));
            cropped(&q, line, name, size(14.5), 170. * z, true, pal.ink);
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
        // Slabs further down fade out under the legend.
        let h = r.height();
        self.strip(ui, r, [(h - 84., 0.), (h - 62., 1.), (h, 1.)]);
        self.legend(&p, r);
    }
    /// Speed of a device in a few words.
    fn state(&self, d: &Device) -> String {
        let l = self.lang;
        let now = d.speed.label();
        if d.failed() {
            l.t("does not work", "nie działa").into()
        } else if d.limited() {
            let can = l.t("can do", "potrafi");
            format!("{now}, {can} {}", d.max_speed.label())
        } else {
            let class = d.id.card.as_ref().map_or("", |c| &c.class);
            format!("{} {class}", l.link(d)).trim_end().into()
        }
    }
    fn zoom_at(&mut self, center: Vec2, by: f32) {
        let old = self.map.zoom;
        self.map.zoom = (old * by).clamp(0.3, 2.5);
        self.map.pan = center - (center - self.map.pan) * (self.map.zoom / old);
    }
    /// The thickness and colour of cables, from slow to fast.
    fn legend(&self, p: &Painter, r: Rect) {
        let (pal, l) = (self.pal, self.lang);
        let end = self.tools_rect(r).left() - 12.;
        let y = r.bottom() - 43.;
        let mut x = r.left() + 28.;
        let slower = l.t("slower than it can", "wolniej, niż potrafi");
        let fast = |s| {
            self.snap
                .ports()
                .iter()
                .any(|p| p.device.as_ref().is_some_and(|d| d.speed == s))
        };
        for (name, speed, slow) in [
            ("12 Mb/s", Speed::Full, false),
            ("480 Mb/s", Speed::High, false),
            ("5 Gb/s", Speed::Super, false),
            ("10 Gb/s", Speed::Plus, false),
            ("20 Gb/s", Speed::Dual, false),
            ("40 Gb/s", Speed::Quad, false),
            ("80 Gb/s", Speed::Octo, false),
            (slower, Speed::High, true),
        ] {
            // Rare ones only where they are in use.
            if speed > Speed::Dual && !fast(speed) {
                continue;
            }
            let w = galley(p, name, 12., false, pal.sub, 200.).size().x;
            if x + 32. + w > end {
                break;
            }
            let (c, wide) = if slow {
                (ORANGE, Speed::Super)
            } else {
                (pal.speed(speed), speed)
            };
            let r = Rect::from_center_size(pos2(x + 13., y), vec2(26., gauge(wide) * 0.8 + 3.));
            vial(p, r, if slow { 0.45 } else { 1. }, c, pal);
            text(p, pos2(x + 33., y), name, 12., false, pal.sub);
            x += 33. + w + 20.;
        }
    }
    /// Panes above the map. The scene below has been captured by now.
    pub fn map_glass(&mut self, ui: &mut Ui, r: Rect, busy: bool) {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().with_clip_rect(r);
        if self.map.lens {
            self.capture(ui, 2, &[r]);
            self.lens(ui, r, busy);
        }
        let tools = self.tools_rect(r);
        let mut blobs = vec![Blob::pane(tools, CORNER)];
        let filter = self.filter_rect(r);
        if self.map.filters {
            let neck = pos2(tools.left() + 64., tools.top() - 6.);
            blobs.push(Blob::pane(filter, CORNER));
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
            let name = l.t("Every port and detail", "Wszystkie porty i szczegóły");
            if toggle(ui, at, &mut self.settings.expert, name, pal) {
                self.map.fit = true;
                self.technical = self.settings.expert;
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
            self.pour(&p, &[Blob::pane(pane, CORNER)], 20., 1.);
            ui.interact(pane, Id::new("inspector"), Sense::click_and_drag());
            self.inspector(ui, pane.shrink2(vec2(28., 26.)));
        }
    }
    /// A round lens at the pointer with its strength in a droplet.
    pub fn lens(&self, ui: &Ui, r: Rect, busy: bool) {
        let ctx = ui.ctx();
        let id = Id::new("lens");
        let last = ctx.data(|d| d.get_temp::<Pos2>(id)).unwrap_or(r.center());
        let over = |m: &Pos2| r.contains(*m) && !busy && m.y > TOP;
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
        let alone = Plan::new(&s, &rules, vec2(600., 5000.));
        assert!(alone.slabs.iter().all(|s| s.rect.left() % NEXT == 0.));
        // A wide window has both controllers next to each other.
        let aside = Plan::new(&s, &rules, vec2(4000., 1000.));
        assert!(aside.size.x > alone.size.x && aside.size.y < alone.size.y);
        for plan in [alone, aside] {
            let rows: Vec<_> = plan.slabs.iter().flat_map(|s| &s.rows).collect();
            assert_eq!(rows.len(), s.ports().len());
            let device = |c: &Cable| Rect::from_min_size(c.to - vec2(0., ITEM.y * 0.5), ITEM);
            let ends = plan.cables.iter().filter(|c| c.end == End::Device);
            let all: Vec<Rect> = plan
                .slabs
                .iter()
                .map(|s| s.rect)
                .chain(ends.map(device))
                .collect();
            for (i, a) in all.iter().enumerate() {
                for b in &all[i + 1..] {
                    assert!(!a.shrink(1.).intersects(*b), "{a:?} {b:?}");
                }
                assert!(
                    a.top() >= 0. && a.right() <= plan.size.x && a.bottom() <= plan.size.y + 1.
                );
            }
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
