//! The tray panel and the notification, both on glass over the real desktop.
use crate::{art::*, glass::*, icons::*, theme::*, widgets::*, *};
use egui::*;

impl App {
    /// What the glass bends: the screen behind the window, or a sample picture.
    fn backdrop(&mut self, ui: &mut Ui) -> Place {
        let r = ui.max_rect();
        let p = ui.painter();
        if !self.desktop(ui, r) {
            if self.demo {
                waves(p, r)
            } else {
                p.rect_filled(r, 0, self.pal.paper);
            }
        }
        self.place.clone().unwrap_or(Place {
            size: r.size(),
            pane: r.shrink(24.),
            icon: None,
            corner: None,
            behind: None,
        })
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let window = ui.max_rect();
        let place = self.backdrop(ui);
        self.capture(ui, 0, &[window]);
        // The panel grows out of a drop above the tray icon.
        let motion = self.motion();
        let id = Id::new("panel-grow");
        if self.parked {
            set_spring(&ctx, id, 1000.);
        } else if motion && (platform::covered() || ctx.cumulative_frame_nr() < 2) {
            // It starts to grow with the first picture that can be seen.
            set_spring(&ctx, id, 0.);
        }
        let t = spring(&ctx, id, 1000., motion, 210., 24.).0 / 1000.;
        let pane = place.pane;
        let seed = match place.icon {
            Some(i) => Rect::from_center_size(
                pos2(
                    i.center().x,
                    if i.top() > pane.center().y {
                        pane.bottom()
                    } else {
                        pane.top()
                    },
                ),
                vec2(60., 44.),
            ),
            None => Rect::from_center_size(pane.center_bottom(), vec2(160., 60.)),
        };
        let now = Rect::from_min_max(seed.min.lerp(pane.min, t), seed.max.lerp(pane.max, t));
        let mut blobs = vec![Blob::pane(now, 34.)];
        if self.pinned && self.shone.is_none() {
            // The picture behind is from before, so let little of it through.
            blobs[0].tint = 4.
        }
        // Without glass the drop would only be a dark blot over the icon.
        let drop = !self.pinned && self.finish() != Finish::Flat;
        if let Some(i) = place.icon.filter(|_| drop) {
            let below = i.top() > pane.center().y;
            let edge = if below { pane.bottom() } else { pane.top() };
            let y = [edge, i.center().y];
            let neck = Rect::from_min_max(
                pos2(i.center().x - 15., y[0].min(y[1])),
                pos2(i.center().x + 15., y[0].max(y[1])),
            );
            let clear = |b: Blob| Blob {
                tint: 0.15,
                blur: 0.1,
                ..b
            };
            blobs.push(clear(Blob::pane(neck, 15.)));
            let drop = Rect::from_center_size(i.center(), Vec2::splat(i.width().max(40.) + 8.));
            blobs.push(clear(Blob::pane(drop, 25.)));
        }
        let p = ui.painter().clone();
        let look = Look {
            floor: place.pane.bottom() + 12.,
            reach: 24.,
            ..self.look(22., 34.)
        };
        pour(&p, self.engine.as_ref(), self.finish(), &blobs, &look);
        // A click next to the glass closes the panel, as with system flyouts.
        let outside = ui.interact(window, Id::new("outside"), Sense::click());
        ui.interact(now, Id::new("pane"), Sense::click_and_drag());
        if outside.clicked() && !self.pinned {
            self.want = None
        }
        let show = ((t - 0.62) / 0.3).clamp(0., 1.);
        if show == 0. {
            return;
        }
        ui.set_opacity(show);
        ui.set_clip_rect(now);
        let p = ui.painter().clone();
        let r = pane.shrink2(vec2(40., 30.));
        let snap = self.snap.clone();
        let ports = snap.ports();
        let count = ports.iter().filter(|p| p.device.is_some()).count();
        let bad = ports
            .iter()
            .filter(|p| p.device.as_ref().is_some_and(|d| d.failed()))
            .count()
            + self.advice.len();
        let total = l.plural(
            count,
            ["device", "devices"],
            ["urządzenie", "urządzenia", "urządzeń"],
        );
        let line = match bad {
            0 if snap.generation == 0 => l.t("Looking for devices…", "Szukam urządzeń…").into(),
            0 => format!(
                "{total}, {}",
                l.t("all at full speed", "wszystko działa jak trzeba")
            ),
            n => {
                let s = l.plural(
                    n,
                    ["needs attention", "need attention"],
                    ["wymaga uwagi", "wymagają uwagi", "wymaga uwagi"],
                );
                format!("{total}, {s}")
            }
        };
        text(&p, r.min + vec2(0., 16.), "USBscape", 25.5, true, pal.ink);
        text(&p, r.min + vec2(0., 42.), &line, 13., false, pal.sub);
        let mut x = r.right() + 8.;
        for (icon, name) in [
            (Icon::Gear, l.t("Settings", "Ustawienia")),
            (Icon::Pin, l.t("Keep open", "Nie zamykaj")),
            (Icon::Expand, l.t("Full app", "Pełna aplikacja")),
        ] {
            let on = icon == Icon::Pin && self.pinned;
            let area = rect(x - 38., r.top() + 1., 38., 38.);
            x -= 38.;
            if icon_button(ui, icon, area, name, on, pal).clicked() {
                match icon {
                    Icon::Pin => {
                        self.pinned = !self.pinned;
                        platform::pin(self.pinned)
                    }
                    Icon::Gear => self.act(Action::Settings),
                    _ => self.act(Action::Map),
                }
            }
        }
        let mut y = r.top() + 70.;
        let failed = ports.iter().find_map(|p| {
            let d = p.device.as_ref().filter(|d| d.failed())?;
            Some((p.key.clone(), self.verdict(p, d), d.id.name.clone()))
        });
        let alert = failed
            .map(|(k, t, name)| {
                (
                    k,
                    words::Tip {
                        title: format!("{name}: {}", t.title),
                        ..t
                    },
                )
            })
            .or_else(|| {
                let a = self.advice.first()?;
                Some((a.subject().to_owned(), self.tip(a)?))
            });
        if let Some((key, tip)) = alert {
            let name = l.t("Show port →", "Pokaż port →");
            let w = galley(&p, name, 13.5, true, pal.warn, 200.).size().x;
            let width = r.width() - w - 48.;
            let left = r.left() + 17.;
            cropped(
                &p,
                pos2(left, y + 10.),
                &tip.title,
                15.,
                width,
                true,
                pal.ink,
            );
            let h = para(
                &p,
                pos2(left, y + 21.),
                &tip.body,
                13.,
                false,
                width,
                pal.sub,
            );
            p.rect_filled(rect(r.left(), y, 3., h + 21.), 1, ORANGE);
            let at = pos2(r.right(), y + 31.);
            if link_right(ui, "show-port", at, name, pal.warn).clicked() {
                self.select(&key);
                self.page = Page::Map;
                self.map.fit = true;
                self.want = Some(Surface::Window);
            }
            y += h + 42.;
        }
        let foot = r.bottom() - 18.;
        let left = Rect::from_min_max(pos2(r.left(), y), pos2(r.left() + 330., foot - 34.));
        scroll(ui, "panel-list", left, |ui, r| {
            let mut y = r.top();
            for (i, h) in snap.roots.iter().enumerate() {
                if h.ports.iter().all(|p| p.device.is_none()) {
                    continue;
                }
                let (title, note) = self.root_name(h, i);
                let version = note.split(" · ").next().unwrap_or_default().to_owned();
                let s = format!("{title} · {version}");
                text(ui.painter(), pos2(r.left(), y + 9.), &s, 12., true, pal.sub);
                y = self.panel_hub(ui, r, y + 20., h, 0) + 10.;
            }
            if count == 0 && snap.generation > 0 {
                let s = l.t("Nothing is connected.", "Nic nie jest podłączone.");
                text(
                    ui.painter(),
                    pos2(r.left(), y + 10.),
                    s,
                    13.5,
                    false,
                    pal.sub,
                );
            }
            y - r.top()
        });
        let right = Rect::from_min_max(pos2(left.right() + 32., y), pos2(r.right(), foot - 34.));
        self.panel_device(ui, right);
        if self.tray || self.demo {
            let s = l.t("Start with Windows", "Uruchamiaj z systemem");
            toggle(
                ui,
                pos2(r.left(), foot),
                &mut self.settings.autostart,
                s,
                pal,
            );
        }
        let s = l.t("Open the full app →", "Otwórz pełną aplikację →");
        if link_right(ui, "full", pos2(r.right(), foot), s, pal.ink).clicked() {
            self.act(Action::Map)
        }
        if let Some(n) = self.panel_notice(ui, pane) {
            self.pour(ui.painter(), &[Blob::pane(n, 20.).tint(3.5)], 12., 1.);
            let text = self
                .notice
                .as_ref()
                .map(|n| n.text.clone())
                .unwrap_or_default();
            para(
                ui.painter(),
                n.min + vec2(20., 12.),
                &text,
                13.5,
                true,
                n.width() - 40.,
                pal.ink,
            );
        }
    }
    fn panel_notice(&mut self, ui: &Ui, pane: Rect) -> Option<Rect> {
        let n = self.notice.as_ref()?;
        if n.since.elapsed() > Duration::from_secs(7) {
            self.notice = None;
            return None;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let w = pane.width() - 80.;
        let mut job =
            text::LayoutJob::simple(n.text.clone(), font(13.5, true), self.pal.ink, w - 40.);
        job.sections[0].format.line_height = Some(13.5 * 1.46);
        let h = ui.painter().layout_job(job).size().y + 24.;
        Some(rect(pane.left() + 40., pane.bottom() - 62. - h, w, h))
    }
    fn panel_hub(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        mut y: f32,
        hub: &usb_core::Hub,
        depth: usize,
    ) -> f32 {
        let pal = self.pal;
        for port in &hub.ports {
            let Some(d) = &port.device else { continue };
            let area = rect(r.left(), y, r.width(), 34.);
            let res = hit(ui, ("row", &port.key), area, &d.id.name);
            if res.clicked() {
                self.select(&port.key)
            }
            let p = ui.painter();
            let on = port.key == self.select;
            if res.hovered() && !on {
                p.rect_filled(area.expand2(vec2(8., 0.)), 9, pal.hover);
            }
            let bad = d.failed() || self.advice.iter().any(|a| a.subject() == port.key);
            let c = if bad { ORANGE } else { pal.speed(d.speed) };
            let x = r.left() + depth as f32 * 22.;
            let mid = area.center().y;
            let at = rect(x, mid - 7., 31., 14.);
            socket(p, at, Plugged::Plug(c), self.oval(port), pal);
            let ink = if bad { pal.warn } else { pal.ink };
            let bold = on || bad;
            let speed = match on {
                true => format!("{} ›", d.speed.label()),
                false => d.speed.label().into(),
            };
            let c = if bold { ink } else { pal.sub };
            let w = right(p, pos2(area.right(), mid), &speed, 13., bold, c);
            let room = area.right() - x - 43. - w - 10.;
            cropped(p, pos2(x + 43., mid), &d.id.name, 13.5, room, bold, ink);
            y += 34.;
            if let Some(h) = d.hub.as_ref().filter(|_| depth < 5) {
                y = self.panel_hub(ui, r, y, h, depth + 1);
            }
        }
        y
    }
    fn panel_device(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let snap = self.snap.clone();
        let Some((port, d)) = snap
            .find(&self.select)
            .and_then(|p| Some((p, p.device.as_ref()?)))
        else {
            return;
        };
        let p = ui.painter().clone();
        let mut y = r.top() + 6.;
        cropped(
            &p,
            pos2(r.left(), y + 5.),
            &d.id.name,
            20.5,
            r.width(),
            true,
            pal.ink,
        );
        let mut place = self.whereabouts(port, d);
        if let Some(v) = d.id.volumes.first() {
            place += &format!(" · {}", v.fs)
        }
        cropped(
            &p,
            pos2(r.left(), y + 27.),
            &place,
            13.,
            r.width(),
            false,
            pal.sub,
        );
        y += 60.;
        text(
            &p,
            pos2(r.left(), y),
            l.t("Link speed", "Prędkość łącza"),
            12.,
            true,
            pal.sub,
        );
        speed_bar(
            &p,
            rect(r.left(), y + 15., r.width(), 30.),
            d.speed,
            d.max_speed,
            pal,
        );
        y += 60.;
        let drive = !d.id.volumes.is_empty();
        if let Some(space) = d.id.space() {
            y = self.room(&p, r, y - 8., "", space) + 4.;
        }
        if let Some(t) = self.history.iter().find(|t| t.device == d.key()).cloned() {
            y = self.last_test(&p, r, y - 2., &t);
        } else {
            let tip = self.verdict(port, d);
            let c = if d.failed() { pal.warn } else { pal.ink };
            y += para(&p, pos2(r.left(), y), &tip.title, 14., true, r.width(), c) + 2.;
            y += para(
                &p,
                pos2(r.left(), y),
                &tip.body,
                13.,
                false,
                r.width(),
                pal.sub,
            ) + 12.;
        }
        if !drive {
            return;
        }
        let area = rect(r.left(), y + 2., r.width(), 44.);
        if primary(
            ui,
            "panel-test",
            area,
            l.t("Test speed", "Testuj prędkość"),
            pal,
        ) {
            self.open_test(&port.key)
        }
        if self.can_eject(d) {
            let s = l.t("Eject safely", "Wysuń bezpiecznie");
            let w = galley(&p, s, 13.5, true, pal.ink, 300.).size().x;
            let at = pos2(r.center().x - w * 0.5, area.bottom() + 26.);
            if link(ui, "panel-eject", at, s, pal.ink).clicked() {
                self.eject(d)
            }
        }
    }
    pub fn toast_view(&mut self, ui: &mut Ui) {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let window = ui.max_rect();
        let place = self.backdrop(ui);
        self.capture(ui, 0, &[window]);
        let id = Id::new("toast-in");
        let motion = self.motion();
        if motion && (platform::covered() || ctx.cumulative_frame_nr() < 2) {
            set_spring(&ctx, id, 90.);
        }
        let off = spring(&ctx, id, 0., motion, 240., 23.).0;
        let pane = place.pane.translate(vec2(off, 0.));
        self.pour(ui.painter(), &[Blob::pane(pane, 28.)], 18., 1.);
        // Stay while the pointer is on it.
        if ctx.pointer_hover_pos().is_some_and(|m| pane.contains(m)) {
            self.opened = Instant::now()
        }
        let life = Duration::from_secs(9);
        match life.checked_sub(self.opened.elapsed()) {
            Some(left) => ctx.request_repaint_after(left),
            None => {
                self.want = None;
                ctx.request_repaint();
            }
        }
        let Some(toast) = &self.toast else {
            self.want = None;
            return;
        };
        let p = ui.painter().clone();
        let r = pane.shrink2(vec2(30., 24.));
        let (key, test) = (toast.port.clone(), toast.test);
        draw(&p, Icon::Logo, r.min + vec2(8., 12.), 16., 2.2, pal.brand);
        let s = l.t("USBscape · just now", "USBscape · przed chwilą");
        text(&p, r.min + vec2(23., 12.), s, 12.5, false, pal.sub);
        let w = r.width();
        cropped(
            &p,
            r.min + vec2(0., 41.),
            &toast.title,
            15.5,
            w,
            true,
            pal.ink,
        );
        para(
            &p,
            r.min + vec2(0., 54.),
            &toast.body,
            13.,
            false,
            w,
            pal.sub,
        );
        let close = rect(r.right() - 26., r.top() - 5., 34., 34.);
        if icon_button(ui, Icon::Close, close, l.t("Close", "Zamknij"), false, pal).clicked() {
            self.want = None
        }
        let name = match test {
            true => l.t("Test speed", "Testuj prędkość"),
            false => l.t("Show on map", "Pokaż na mapie"),
        };
        let w = galley(&p, name, 13.5, true, pal.ink, 300.).size().x + 32.;
        let go = rect(r.left(), r.bottom() - 34., w, 34.);
        if primary(ui, "toast-go", go, name, pal) {
            if test {
                self.open_test(&key)
            } else {
                self.select(&key);
                self.act(Action::Map)
            }
        }
        let at = pos2(go.right() + 18., go.center().y);
        if link(ui, "toast-no", at, l.t("Ignore", "Ignoruj"), pal.ink).clicked() {
            self.want = None
        }
    }
}
/// A colourful stand-in for a desktop, used only with sample data.
fn waves(p: &Painter, r: Rect) {
    p.rect_filled(r, 0, Color32::from_rgb(0xF0, 0xEA, 0xDD));
    let colors = [
        0x1E3FD8,
        0xFF7A1A,
        0xFF4F8B,
        0xFFD84D,
        0x0E9F8E,
        0x1E3FD8u32,
    ];
    for (i, c) in colors.into_iter().enumerate() {
        let c = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        let edge = |x: f32, k: f32| {
            let t = x / 190. + i as f32 * 0.55;
            r.top()
                + r.height() * (0.02 + 0.175 * i as f32)
                + 46. * t.sin()
                + 16. * (t * 2.1).cos()
                + k * (104. + 14. * (t * 1.3).cos())
        };
        let mut mesh = Mesh::default();
        for step in 0..=60 {
            let x = r.width() * step as f32 / 60.;
            mesh.colored_vertex(pos2(r.left() + x, edge(x, 0.)), c);
            mesh.colored_vertex(pos2(r.left() + x, edge(x, 1.)), c);
            if step > 0 {
                let n = mesh.vertices.len() as u32;
                mesh.add_triangle(n - 4, n - 3, n - 2);
                mesh.add_triangle(n - 3, n - 2, n - 1);
            }
        }
        p.add(mesh);
        for k in 1..6 {
            let line = (0..=60)
                .map(|s| {
                    let x = r.width() * s as f32 / 60.;
                    pos2(r.left() + x, edge(x, k as f32 / 6.))
                })
                .collect();
            let c = Color32::from_white_alpha(110);
            p.add(Shape::line(line, Stroke::new(1.0_f32, c)));
        }
    }
}
