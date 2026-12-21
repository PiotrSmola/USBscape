//! The full window: paper, toolbar, notices and the consent sheet.
use crate::{glass::*, icons::*, theme::*, widgets::*, *};
use egui::*;

/// All of a texture.
const WHOLE: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(1., 1.),
};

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
        let at = ctx.input(|i| i.viewport().inner_rect);
        let at = at.map_or(Vec2::ZERO, |w| {
            let own = (w.min.to_vec2() * scale).round();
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
    fn sheer(&mut self, ctx: &Context, r: Rect) -> Option<TextureId> {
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
        let floats = [area.min.x, area.min.y, r.width(), r.height(), c, tint];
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
        let mut below = epaint::Mesh::with_texture(id);
        below.add_rect_with_uv(area, WHOLE, Color32::WHITE);
        let below = epaint::ClippedShape {
            clip_rect: r,
            shape: Shape::mesh(below),
        };
        let how = (&look, tint, finish);
        let e = self.engine.as_mut()?;
        Some(e.paper(ctx, vec![below], key.value(), passes, how))
    }
    pub fn paper(&mut self, ui: &Ui, r: Rect) {
        let sheer = self.sheer(ui.ctx(), r);
        let p = ui.painter();
        if let Some(id) = sheer {
            p.image(id, r, WHOLE, Color32::WHITE);
        } else {
            p.rect_filled(r, 0, self.pal.paper);
        }
        for x in 0..(r.width() / 24.) as usize + 1 {
            for y in 0..(r.height() / 24.) as usize + 1 {
                let at = r.min + vec2(12. + x as f32 * 24., 12. + y as f32 * 24.);
                p.circle_filled(at, 0.9, self.pal.dot);
            }
        }
    }
    pub fn window(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let ctx = ui.ctx().clone();
        self.paper(ui, r);
        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            self.window_size = Some(r.size())
        }
        let busy = self.bench.consent.is_some() || self.greeting();
        // Nothing under the consent sheet reacts, not even to the keyboard.
        let under = &mut ui.new_child(UiBuilder::new().max_rect(r));
        if busy {
            under.visuals_mut().disabled_alpha = 1.;
            under.disable()
        }
        let bar = rect(20., 16., (r.width() - 180.).clamp(700., 820.), 52.);
        let mut regions = vec![bar];
        let mut callouts = vec![];
        match self.page {
            Page::Map => {
                regions.extend(self.map_panes(r));
                callouts = self.map_view(under, r, busy);
                regions.extend(callouts.iter().map(|c| c.body.expand(14.)));
            }
            Page::Bench => self.bench_view(under, r),
            Page::History => self.history_view(under, r),
            Page::Settings => self.settings_view(under, r),
        }
        let notice = self.notice_rect(under, r);
        regions.extend(notice);
        self.capture(under, 1, &regions);
        match self.page {
            Page::Map => self.map_glass(under, r, callouts, busy),
            // The consent sheet needs the same scene as the lens on the chart.
            Page::Bench if !busy => self.bench_glass(under, r, busy),
            _ => {}
        }
        self.toolbar(under, r, bar);
        if let Some(n) = notice {
            self.notice_view(under, n)
        }
        if self.greeting() {
            self.greet(ui, r)
        } else if busy {
            self.consent(ui, r)
        }
    }
    fn toolbar(&mut self, ui: &mut Ui, r: Rect, bar: Rect) {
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
        self.pour(&p, &[Blob::pane(bar, 21.)], 17., 1.);
        draw(
            &p,
            Icon::Logo,
            pos2(bar.left() + 29., 42.),
            23.,
            2.,
            pal.brand,
        );
        text(
            &p,
            pos2(bar.left() + 48., 42.),
            "USBscape",
            17.5,
            true,
            pal.ink,
        );
        p.vline(
            bar.left() + 160.,
            27.0..=57.,
            Stroke::new(1.0_f32, pal.line),
        );
        let names = [
            (Page::Map, l.t("Map", "Mapa")),
            (Page::Bench, l.t("Speed test", "Test prędkości")),
            (Page::History, l.t("History", "Historia")),
            (Page::Settings, l.t("Settings", "Ustawienia")),
        ];
        let widths = names.map(|(_, s)| galley(&p, s, 13.5, true, pal.ink, 300.).size().x + 32.);
        let mut x = bar.right() - 9. - widths.iter().sum::<f32>();
        let search = Rect::from_min_max(pos2(bar.left() + 200., 26.), pos2(x - 14., 58.));
        draw(
            &p,
            Icon::Search,
            pos2(bar.left() + 185., 42.),
            16.,
            2.,
            pal.sub,
        );
        let hint = l.t("Search devices, ports…", "Szukaj urządzenia, portu…");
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
        // The indicator is a drop that stretches while it travels.
        let current = names.iter().position(|n| n.0 == self.page).unwrap_or(0);
        let start = x + widths[..current].iter().sum::<f32>();
        let id = Id::new("tab");
        let motion = self.motion();
        let (a, v) = spring(&ctx, id.with("x"), start, motion, 330., 25.);
        let (w, _) = spring(&ctx, id.with("w"), widths[current], motion, 330., 27.);
        let stretch = (v.abs() * 0.022).min(26.);
        let drop = rect(
            a - stretch * 0.5,
            21. + stretch * 0.12,
            w + stretch,
            42. - stretch * 0.24,
        );
        let look = Look {
            tint: if pal.dark {
                pal.hover.lerp_to_gamma(pal.sub, 0.25)
            } else {
                Color32::WHITE
            },
            shadow: if pal.dark { 0.13 } else { 0.05 },
            ..self.look(9., 1.)
        };
        let blob = Blob::pane(drop, 16.).tint(if pal.dark { 1.5 } else { 3.2 });
        pour(&p, self.engine.as_ref(), self.finish(), &[blob], &look);
        for ((page, name), w) in names.into_iter().zip(widths) {
            let area = rect(x, 21., w, 42.);
            if hit(ui, ("tab", name), area, name).clicked() {
                self.page = page
            }
            let on = page == self.page;
            let c = if on { pal.ink } else { pal.sub };
            centered(&p, area.center(), name, 13.5, on, c);
            x += w;
        }
        let mut end = r.right() - 8.;
        if cfg!(windows) {
            let buttons = [
                (Icon::Close, l.t("Close", "Zamknij")),
                (Icon::Maximize, l.t("Maximize", "Maksymalizuj")),
                (Icon::Minimize, l.t("Minimize", "Minimalizuj")),
            ];
            for (icon, name) in buttons {
                let area = rect(end - 44., 20., 44., 40.);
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
        if self.page == Page::Map {
            let names = [
                (false, l.t("Simple", "Prosty")),
                (true, l.t("Expert", "Ekspert")),
            ];
            let wide = end - bar.right() > 170.;
            let at = if wide {
                pos2(bar.right() + 40., 42.)
            } else {
                pos2(26., 92.)
            };
            let before = self.settings.expert;
            words(ui, "mode", at, &mut self.settings.expert, &names, pal);
            if before != self.settings.expert {
                self.map.fit = true;
                self.technical = self.settings.expert;
            }
        }
        if self.demo && r.width() > 1240. {
            let s = l.t("Sample data", "Dane przykładowe");
            right(&p, pos2(end - 16., 42.), s, 12., true, pal.warn);
        }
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
        self.pour(&p, &[Blob::pane(n, 23.)], 12., 1.);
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
        ui.interact(r, Id::new("veil"), Sense::click_and_drag());
        let sheet = Rect::from_center_size(r.center(), vec2(480., 312.));
        self.capture(ui, 2, &[sheet]);
        let look = Look {
            level: 2,
            ..self.look(22., 1.)
        };
        let blobs = [Blob::pane(sheet, 34.)];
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
        ui.interact(r, Id::new("veil"), Sense::click_and_drag());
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
        self.capture(ui, 2, &[sheet]);
        let look = Look {
            level: 2,
            ..self.look(22., 1.)
        };
        let blob = Blob::pane(sheet, 32.).tint(2.);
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
            "{} · {} · {} · {amount}",
            c.target.record.name,
            v.drive,
            l.profile(profile)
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
