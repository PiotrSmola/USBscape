//! The full window: paper, toolbar, notices and the consent sheet.
use crate::{glass::*, icons::*, theme::*, widgets::*, *};
use egui::*;

/// All of a texture.
const WHOLE: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(1., 1.),
};

/// Pages start below the navigation.
pub const TOP: f32 = 88.;

struct Nav {
    pages: [(Page, &'static str, Rect); 4],
    plug: Rect,
    swing: f32,
    end: f32,
}
impl App {
    /// 0 for solid panes, 1 for the clearest glass that text allows.
    fn clarity(&self) -> f32 {
        let c = f32::from(self.settings.clarity.min(100)) / 100.;
        // Without refraction clear glass would only look like a missing pane.
        if self.finish() == Finish::Glass {
            c
        } else {
            c * 0.5
        }
    }
    /// The first start asks how clear the glass should be.
    pub fn greeting(&self) -> bool {
        !self.settings.welcomed
            && self.surface == Some(Surface::Window)
            && self.finish() != Finish::Flat
    }
    pub fn look(&self, bezel: f32, join: f32) -> Look {
        let c = self.clarity();
        Look {
            least: 0.9 - 0.84 * c,
            goal: if self.pal.dark {
                0.18 + 0.1 * c
            } else {
                0.82 - 0.09 * c
            },
            bezel,
            join,
            shadow: if self.pal.dark { 0.4 } else { 0.1 },
            tint: self.pal.glass,
            rim: if self.pal.dark { 0.42 } else { 1. },
            level: usize::from(self.surface == Some(Surface::Window)),
            floor: 1e6,
            reach: 1e6,
        }
    }
    pub fn pour(&self, p: &Painter, blobs: &[Blob], bezel: f32, join: f32) {
        let look = self.look(bezel, join);
        pour(p, self.engine.as_ref(), self.finish(), blobs, &look);
    }
    pub fn capture(&mut self, ui: &Ui, level: usize, regions: &[Rect]) {
        if self.finish() == Finish::Flat {
            return;
        }
        let layer = ui.layer_id();
        if let Some(e) = &mut self.engine {
            e.capture(ui.ctx(), &[layer], (level, LIGHT), regions, self.pal.paper)
        }
    }
    /// Where the picture of the desktop belongs. It stays in place on the
    /// screen while the window moves.
    fn below(&self, ctx: &Context, r: Rect) -> Option<(TextureId, Rect)> {
        let b = self.behind.as_ref()?;
        let scale = ctx.pixels_per_point();
        let corner = self.place.as_ref().and_then(|p| p.corner);
        let corner = corner.or_else(|| {
            let window = ctx.input(|i| i.viewport().inner_rect)?;
            Some((window.min.to_vec2() * scale).round())
        });
        let at = corner.map_or(Vec2::ZERO, |own| {
            (vec2(b.origin[0] as f32, b.origin[1] as f32) - own) / scale
        });
        let size = b.size().map(|v| v as f32 / scale);
        Some((b.id, Rect::from_min_size(r.min + at, size.into())))
    }
    /// Paint the desktop under a panel. False without a picture of it.
    pub fn desktop(&self, ui: &Ui, r: Rect) -> bool {
        let Some((id, area)) = self.below(ui.ctx(), r) else {
            return false;
        };
        ui.painter().rect_filled(r, 0, self.pal.paper);
        ui.painter().image(id, area, WHOLE, Color32::WHITE);
        true
    }
    /// The paper of the full window, with the desktop shining through it.
    fn sheer(&mut self, ctx: &Context, r: Rect) -> Option<(TextureId, Rect)> {
        let finish = self.finish();
        let (id, area) = self.below(ctx, r).filter(|_| finish != Finish::Flat)?;
        let c = self.clarity();
        let look = Look {
            bezel: 1.,
            rim: 0.,
            shadow: 0.,
            tint: self.pal.paper,
            least: 1. - 0.85 * c,
            goal: if self.pal.dark {
                0.14 + 0.1 * c
            } else {
                0.88 - 0.12 * c
            },
            level: 0,
            ..self.look(1., 1.)
        };
        // Clears up softly once the first picture is there.
        let age = self.shone.map_or(1., |t| t.elapsed().as_secs_f32() / 0.4);
        if age < 1. {
            ctx.request_repaint()
        }
        let tint = 1. + 2. * (1. - age).max(0.);
        // Clear glass shows shapes, less clear glass only calm colours.
        let passes = if self.settings.clarity < 85 {
            HEAVY
        } else {
            LIGHT
        };
        let turn = self.behind.as_ref().map(|b| b.turn);
        let floats = [area.width(), area.height(), c, tint];
        let bits = floats.map(f32::to_bits);
        let scale = ctx.pixels_per_point().to_bits();
        let key = Id::new((
            turn,
            bits,
            scale,
            passes,
            finish == Finish::Glass,
            look.tint,
        ));
        // The part of the picture that the window covers now.
        let part = |p: Pos2| ((p - area.min) / area.size()).to_pos2();
        let part = Rect::from_min_max(part(r.min), part(r.max));
        let how = (&look, tint, finish);
        let e = self.engine.as_mut()?;
        let id = e.paper(ctx, (id, area.size()), key.value(), passes, how);
        Some((id, part))
    }
    pub fn paper(&mut self, ui: &Ui, r: Rect) {
        let sheer = self.sheer(ui.ctx(), r);
        let p = ui.painter();
        if let Some((id, part)) = sheer {
            p.image(id, r, part, Color32::WHITE);
        } else {
            p.rect_filled(r, 0, self.pal.paper);
        }
        // The navigation needs the same picture again.
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("paper"), sheer));
    }
    /// The page fades out under the navigation. There is no bar.
    fn fade(&self, ui: &Ui, r: Rect) {
        self.strip(ui, r, [(0., 1.), (TOP - 16., 1.), (TOP - 2., 0.)]);
    }
    /// The background again, over the page. Heights with how much covers there.
    pub fn strip(&self, ui: &Ui, r: Rect, ends: [(f32, f32); 3]) {
        let sheer = ui
            .ctx()
            .data(|d| d.get_temp::<Option<(TextureId, Rect)>>(Id::new("paper")));
        let sheer = sheer.flatten();
        let id = sheer.map(|s| s.0).unwrap_or_default();
        let mut mesh = epaint::Mesh::with_texture(id);
        let c = if sheer.is_some() {
            Color32::WHITE
        } else {
            self.pal.paper
        };
        for (y, alpha) in ends {
            for x in [0., 1.] {
                mesh.vertices.push(epaint::Vertex {
                    pos: r.min + vec2(r.width() * x, y),
                    uv: match sheer {
                        Some((_, part)) => part.lerp_inside(vec2(x, y / r.height())),
                        None => epaint::WHITE_UV,
                    },
                    color: c.gamma_multiply(alpha),
                });
            }
        }
        for i in [0, 2] {
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 2, i + 3);
        }
        ui.painter().add(mesh);
    }
    /// A large pane that carries a page.
    pub fn sheet(&mut self, ui: &Ui, r: Rect) {
        self.capture(ui, 0, &[r]);
        let look = Look {
            level: 0,
            ..self.look(18., 1.)
        };
        let blob = [Blob::pane(r, map::CORNER)];
        pour(
            ui.painter(),
            self.engine.as_ref(),
            self.finish(),
            &blob,
            &look,
        );
    }
    pub fn window(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let ctx = ui.ctx().clone();
        self.paper(ui, r);
        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            self.window_size = Some(r.size())
        }
        self.guide();
        let busy = self.bench.consent.is_some() || self.greeting() || self.guided();
        // Nothing under the consent sheet reacts, not even to the keyboard.
        let under = &mut ui.new_child(UiBuilder::new().max_rect(r));
        if busy {
            under.visuals_mut().disabled_alpha = 1.;
            under.disable()
        }
        let nav = self.nav(under, r);
        let mut regions = vec![rect(0., 0., nav.end + 20., TOP)];
        match self.page {
            Page::Map => {
                regions.extend(self.map_panes(r));
                self.map_view(under, r, busy);
            }
            Page::Bench => self.bench_view(under, r),
            Page::History => self.history_view(under, r),
            Page::Settings => self.settings_view(under, r),
        }
        self.fade(under, r);
        self.rope(under, &nav);
        let notice = self.notice_rect(under, r);
        regions.extend(notice);
        self.capture(under, 1, &regions);
        match self.page {
            Page::Map => self.map_glass(under, r, busy),
            // The consent sheet needs the same scene as the lens on the chart.
            Page::Bench if !busy && self.bench.mode == Mode::Drive => {
                self.bench_glass(under, r, busy)
            }
            _ => {}
        }
        self.toolbar(under, r, &nav);
        if let Some(n) = notice {
            self.notice_view(under, n)
        }
        if self.greeting() {
            self.greet(ui, r)
        } else if self.bench.consent.is_some() {
            self.consent(ui, r)
        } else if self.news.is_some() {
            self.news_view(ui, r)
        } else if self.tour.is_some() {
            self.tour_view(ui, r, &nav.pages.map(|(page, _, area)| (page, area)))
        }
        self.caption(ui, r);
    }
    /// Where the page names are, and where the plug is on its way.
    fn nav(&self, ui: &Ui, r: Rect) -> Nav {
        let (l, ctx) = (self.lang, ui.ctx());
        let names = [
            (Page::Map, l.t("Map", "Mapa")),
            (Page::Bench, l.t("Tests", "Testy")),
            (Page::History, l.t("History", "Historia")),
            (Page::Settings, l.t("Settings", "Ustawienia")),
        ];
        let mut x = r.left() + if r.width() < 1100. { 172. } else { 206. };
        let pages = names.map(|(page, name)| {
            let w = galley(ui.painter(), name, 14.5, true, self.pal.ink, 300.);
            let area = rect(x, 14., w.size().x + 28., 36.);
            x = area.right() + 4.;
            (page, name, area)
        });
        let on = pages
            .iter()
            .find(|p| p.0 == self.page)
            .map_or(pages[0].2, |p| p.2);
        let id = Id::new("tab");
        let motion = self.motion();
        let (at, v) = spring(ctx, id.with("x"), on.center().x, motion, 250., 21.);
        let (w, _) = spring(ctx, id.with("w"), on.width(), motion, 330., 27.);
        // On the way the plug is pulled out and the cable swings.
        let pull = (v.abs() * 0.012).min(9.);
        let plug = Rect::from_center_size(pos2(at, 32. + pull * 0.5), vec2(w - pull, 36. - pull));
        Nav {
            pages,
            plug,
            swing: (v * 0.05).clamp(-46., 46.),
            end: x,
        }
    }
    /// The cable from the logo to the current page.
    fn rope(&self, ui: &Ui, nav: &Nav) {
        let from = pos2(33., 44.);
        let to = nav.plug.center_bottom() + vec2(0., 6.);
        let deep = 84. - nav.swing.abs() * 0.2;
        let path = epaint::CubicBezierShape::from_points_stroke(
            [
                from,
                pos2(from.x + 2., deep),
                pos2(to.x + nav.swing, deep),
                to - vec2(0., 8.),
            ],
            false,
            Color32::TRANSPARENT,
            Stroke::NONE,
        )
        .flatten(Some(0.1));
        tube(ui.painter(), &path, 8., 4.5, self.pal.brand, self.pal);
    }
    fn toolbar(&mut self, ui: &mut Ui, r: Rect, nav: &Nav) {
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let drag = ui.interact(
            Rect::from_min_max(r.min, pos2(r.right(), 72.)),
            Id::new("title"),
            Sense::click_and_drag(),
        );
        if cfg!(windows) {
            if drag.drag_started() {
                ctx.send_viewport_cmd(Cmd::StartDrag)
            }
            if drag.double_clicked() {
                ctx.send_viewport_cmd(Cmd::Maximized(!maximized))
            }
        }
        draw(&p, Icon::Logo, pos2(33., 32.), 24., 2., pal.brand);
        text(&p, pos2(53., 32.), "USBscape", 18.5, true, pal.ink);
        // A plug: the housing around the word and the collar of its cable.
        let collar =
            Rect::from_center_size(nav.plug.center_bottom() + vec2(0., 3.), vec2(17., 14.));
        let look = Look {
            shadow: if pal.dark { 0.2 } else { 0.07 },
            ..self.look(8., 9.)
        };
        let look = Look {
            tint: if pal.dark {
                pal.hover.lerp_to_gamma(pal.sub, 0.3)
            } else {
                Color32::WHITE
            },
            ..look
        };
        let much = if pal.dark { 1.5 } else { 2.2 };
        let blobs = [
            Blob::pane(nav.plug, 9.).tint(much),
            Blob::pane(collar, 4.).tint(much),
        ];
        pour(&p, self.engine.as_ref(), self.finish(), &blobs, &look);
        for (page, name, area) in nav.pages {
            let res = hit(ui, ("tab", name), area, name);
            if res.clicked() {
                self.page = page
            }
            let on = page == self.page;
            if res.hovered() && !on {
                p.rect_filled(area, 9, pal.hover);
            }
            let c = if on { pal.ink } else { pal.sub };
            centered(&p, area.center(), name, 14.5, on, c);
        }
        // The window buttons come last, over everything.
        let end = r.right() - if cfg!(windows) { 140. } else { 8. };
        let wide = (end - nav.end - 30.).clamp(120., 230.);
        let well = rect(end - 12. - wide, 15., wide, 34.);
        p.rect_filled(well, 9, pal.hover);
        let glass = well.left_center() + vec2(18., 0.);
        draw(&p, Icon::Search, glass, 15., 2., pal.sub);
        let search = well.with_min_x(well.left() + 33.);
        let hint = l.t("Search", "Szukaj");
        let field = ui.put(
            search,
            TextEdit::singleline(&mut self.search)
                .id(Id::new("search"))
                .frame(false)
                .vertical_align(Align::Center)
                .desired_width(search.width())
                .hint_text(RichText::new(hint).color(pal.faint)),
        );
        if ui.is_enabled() && ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
            field.request_focus()
        }
        if field.changed() && !matches!(self.page, Page::History | Page::Map) {
            self.page = Page::Map
        }
        if self.demo && r.width() > 1240. {
            let s = l.t("Sample data", "Dane przykładowe");
            right(&p, pos2(well.left() - 20., 32.), s, 12., true, pal.warn);
        }
    }
    /// Window buttons and edges. They work even while a sheet is open.
    fn caption(&mut self, ui: &Ui, r: Rect) {
        if !cfg!(windows) {
            return;
        }
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let p = ui.painter().clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let mut end = r.right() - 8.;
        let buttons = [
            (Icon::Close, l.t("Close", "Zamknij")),
            (Icon::Maximize, l.t("Maximize", "Maksymalizuj")),
            (Icon::Minimize, l.t("Minimize", "Minimalizuj")),
        ];
        for (icon, name) in buttons {
            let area = rect(end - 44., 12., 44., 40.);
            let res = hit(ui, ("caption", name), area, name);
            let mut c = pal.ink;
            if res.hovered() {
                let close = icon == Icon::Close;
                let bg = if close {
                    Color32::from_rgb(196, 43, 28)
                } else {
                    pal.hover
                };
                p.rect_filled(area.shrink(3.), 10, bg);
                if close {
                    c = Color32::WHITE
                }
            }
            draw(&p, icon, area.center(), 16., 1.9, c);
            if res.clicked() {
                match icon {
                    Icon::Minimize => ctx.send_viewport_cmd(Cmd::Minimized(true)),
                    Icon::Maximize => ctx.send_viewport_cmd(Cmd::Maximized(!maximized)),
                    _ if self.tray => self.want = None,
                    _ => self.leave(),
                }
                ctx.request_repaint();
            }
            end -= 44.;
        }
        if !maximized {
            self.edges(ui, r)
        }
    }
    /// Keeps clicks from what lies under a sheet. Its top still moves the window.
    pub fn veil(&self, ui: &Ui, r: Rect) -> Response {
        let res = ui.interact(r, Id::new("veil"), Sense::click_and_drag());
        let from = ui.input(|i| i.pointer.press_origin());
        if cfg!(windows) && res.drag_started() && from.is_some_and(|m| m.y < 72.) {
            ui.ctx().send_viewport_cmd(Cmd::StartDrag)
        }
        res
    }
    /// Resize handles, because the window has no system frame.
    fn edges(&self, ui: &Ui, r: Rect) {
        use ResizeDirection::*;
        let g = 6.;
        for (dir, cursor, area) in [
            (
                North,
                CursorIcon::ResizeNorth,
                Rect::from_min_max(r.min, pos2(r.right(), g)),
            ),
            (
                South,
                CursorIcon::ResizeSouth,
                Rect::from_min_max(pos2(0., r.bottom() - g), r.max),
            ),
            (
                West,
                CursorIcon::ResizeWest,
                Rect::from_min_max(r.min, pos2(g, r.bottom())),
            ),
            (
                East,
                CursorIcon::ResizeEast,
                Rect::from_min_max(pos2(r.right() - g, 0.), r.max),
            ),
            (
                NorthWest,
                CursorIcon::ResizeNorthWest,
                rect(0., 0., 14., 14.),
            ),
            (
                NorthEast,
                CursorIcon::ResizeNorthEast,
                rect(r.right() - 14., 0., 14., 14.),
            ),
            (
                SouthWest,
                CursorIcon::ResizeSouthWest,
                rect(0., r.bottom() - 14., 14., 14.),
            ),
            (
                SouthEast,
                CursorIcon::ResizeSouthEast,
                rect(r.right() - 14., r.bottom() - 14., 14., 14.),
            ),
        ] {
            let id = Id::new(("edge", format!("{dir:?}")));
            let res = ui.interact(area, id, Sense::drag()).on_hover_cursor(cursor);
            if res.drag_started() {
                ui.ctx().send_viewport_cmd(Cmd::BeginResize(dir))
            }
        }
    }
    fn notice_rect(&mut self, ui: &Ui, r: Rect) -> Option<Rect> {
        let n = self.notice.as_ref()?;
        let life = if n.action.is_some() { 14. } else { 7. };
        let left = life - n.since.elapsed().as_secs_f32();
        if left <= 0. {
            self.notice = None;
            return None;
        }
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32(left));
        let p = ui.painter();
        let max = (r.width() - 260.).min(760.);
        let mut w = galley(p, &n.text, 13.5, true, self.pal.ink, max).size().x + 78.;
        if let Some((name, _)) = &n.action {
            w += galley(p, name, 13.5, true, self.pal.ink, 300.).size().x + 28.
        }
        let mut center = r.center().x;
        if self.page == Page::Map
            && let Some(i) = self.inspector_rect(r)
        {
            center = (r.left() + i.left()) * 0.5
        }
        Some(rect((center - w * 0.5).max(16.), r.bottom() - 128., w, 46.))
    }
    fn notice_view(&mut self, ui: &mut Ui, n: Rect) {
        let pal = self.pal;
        let p = ui.painter().clone();
        self.pour(&p, &[Blob::pane(n, map::CORNER)], 12., 1.);
        ui.interact(n, Id::new("notice"), Sense::click_and_drag());
        let Some(notice) = &self.notice else { return };
        let mut end = n.right() - 44.;
        let mut deed = None;
        if let Some((name, d)) = &notice.action {
            let at = pos2(end - 4., n.center().y);
            if link_right(ui, "notice-do", at, name, pal.brand).clicked() {
                deed = Some(d.clone())
            }
            end -= galley(&p, name, 13.5, true, pal.ink, 300.).size().x + 24.;
        }
        let at = n.left_center() + vec2(22., 0.);
        cropped(&p, at, &notice.text, 13.5, end - at.x, true, pal.ink);
        let x = rect(n.right() - 42., n.top() + 5., 36., 36.);
        if icon_button(
            ui,
            Icon::Close,
            x,
            self.lang.t("Dismiss", "Ukryj"),
            false,
            pal,
        )
        .clicked()
        {
            self.notice = None
        }
        if let Some(d) = deed {
            self.deed(d)
        }
    }
    /// Everything behind this sheet is the preview.
    fn greet(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        self.veil(ui, r);
        let sheet = Rect::from_center_size(r.center(), vec2(480., 312.));
        self.capture(ui, glass::SHEET, &[sheet]);
        let look = Look {
            level: glass::SHEET,
            ..self.look(22., 1.)
        };
        let blobs = [Blob::pane(sheet, 18.)];
        pour(&p, self.engine.as_ref(), self.finish(), &blobs, &look);
        let inner = sheet.shrink2(vec2(36., 32.));
        let title = l.t(
            "How clear should the glass be?",
            "Jak przezroczyste ma być szkło?",
        );
        text(&p, inner.min + vec2(0., 12.), title, 23., true, pal.ink);
        let s = l.t(
            "Move the slider and watch the window. You can change this later in Settings.",
            "Przesuń suwak i patrz na okno. Później zmienisz to w ustawieniach.",
        );
        let w = inner.width();
        let h = para(&p, inner.min + vec2(0., 34.), s, 13.5, false, w, pal.sub);
        let y = inner.top() + 34. + h + 16.;
        let name = l.t("Transparency", "Przezroczystość");
        let area = rect(inner.left(), y, w, 28.);
        slider(
            ui,
            "welcome-clarity",
            area,
            &mut self.settings.clarity,
            name,
            pal,
        );
        self.clarity_note(&p, pos2(inner.left(), y + 42.), w);
        let go = rect(inner.right() - 150., inner.bottom() - 44., 150., 44.);
        if primary(ui, "welcome", go, l.t("Done", "Gotowe"), pal) {
            self.settings.welcomed = true
        }
    }
    fn consent(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let Some(mut c) = self.bench.consent.take() else {
            return;
        };
        let p = ui.painter().clone();
        self.veil(ui, r);
        p.rect_filled(
            r,
            0,
            Color32::from_black_alpha(if pal.dark { 110 } else { 46 }),
        );
        let profile = c.target.record.result.profile;
        let raw = profile.raw();
        let body = if raw {
            l.t(
                "Reads the physical disk directly and needs administrator rights. Nothing is written. Type the device name to confirm.",
                "Czyta bezpośrednio z fizycznego dysku i wymaga praw administratora. Niczego nie zapisuje. Wpisz nazwę urządzenia, żeby potwierdzić.",
            )
        } else {
            l.t(
                "The test creates its own temporary file and deletes it afterwards. A counterfeit or failing drive can still damage files already on it, so copy anything important first.",
                "Test tworzy własny plik tymczasowy i kasuje go na końcu. Podrobiony lub psujący się nośnik może jednak uszkodzić pliki, które już na nim są, więc ważne rzeczy najpierw skopiuj.",
            )
        };
        let size = vec2(460., if raw { 330. } else { 300. });
        let sheet = Rect::from_center_size(r.center(), size);
        self.capture(ui, glass::SHEET, &[sheet]);
        let look = Look {
            level: glass::SHEET,
            ..self.look(22., 1.)
        };
        let blob = Blob::pane(sheet, 18.).tint(2.);
        pour(&p, self.engine.as_ref(), self.finish(), &[blob], &look);
        let mut inner = sheet.shrink2(vec2(34., 30.));
        let title = if raw {
            l.t("Read the raw disk?", "Czytać surowy dysk?")
        } else {
            l.t("Write test files?", "Zapisać pliki testowe?")
        };
        text(&p, inner.min + vec2(0., 12.), title, 23., true, pal.ink);
        let v = &c.target.volume;
        let amount = match profile {
            Profile::Endurance => format!("{} {}", l.t("up to", "do"), l.size(c.bytes)),
            _ => l.size(c.bytes),
        };
        let line = format!(
            "{} ({}), {}, {amount}",
            c.target.record.name,
            v.drive,
            l.profile(profile).to_lowercase()
        );
        cropped(
            &p,
            inner.min + vec2(0., 41.),
            &line,
            13.5,
            inner.width(),
            true,
            pal.sub,
        );
        let h = para(
            &p,
            inner.min + vec2(0., 60.),
            body,
            13.5,
            false,
            inner.width(),
            pal.sub,
        );
        inner.min.y += 60. + h + 26.;
        if raw {
            let hint = c.target.record.name.clone();
            field(
                ui,
                "consent-name",
                rect(inner.left(), inner.top() - 14., inner.width(), 28.),
                &mut c.typed,
                &hint,
                pal,
            );
            c.checked = c.typed == hint;
        } else {
            let say = l.t("This is the right drive", "To jest właściwy nośnik");
            toggle(ui, inner.min, &mut c.checked, say, pal);
        }
        let y = sheet.bottom() - 74.;
        let go = rect(inner.right() - 176., y, 176., 44.);
        let name = l.t("Start test", "Rozpocznij test");
        let cancel = l.t("Cancel", "Anuluj");
        if link(
            ui,
            "consent-no",
            pos2(inner.left(), go.center().y),
            cancel,
            pal.ink,
        )
        .clicked()
        {
            return;
        }
        if !c.checked {
            disabled(ui, go, name, pal)
        } else if primary(ui, "consent-yes", go, name, pal) {
            self.start_test(c);
            return;
        }
        self.bench.consent = Some(c);
    }
}
