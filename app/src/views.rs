use super::*;
use disk_bench::{Grade, Phase, Report};
use egui::*;
use paint::*;
use storage::{Label, Quality, Theme};
use usb_core::{Device, Port, Speed};

fn area(ui: &mut Ui, r: Rect, key: &str) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(key)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}
fn size(b: u64) -> String {
    if b < 1_000_000_000 {
        format!("{:.0} MB", b as f64 / 1e6)
    } else {
        format!("{:.1} GB", b as f64 / 1e9)
    }
}
fn date(t: u64) -> String {
    chrono::DateTime::from_timestamp_millis(t as i64)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d  %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
fn line(ui: &mut Ui, a: &str, b: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(a).color(Palette::new(ui.visuals().dark_mode).sub));
        ui.strong(b);
    });
}
impl App {
    pub fn window(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let l = self.lang;
        let ctx = ui.ctx().clone();
        let r = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(r, 0, pal.bg);
        for x in (12..r.width() as usize).step_by(24) {
            for y in (12..r.height() as usize).step_by(24) {
                p.circle_filled(pos2(x as f32, y as f32), 0.92, pal.grid);
            }
        }
        let w = r.width();
        let available = w - if cfg!(windows) { 153. } else { 24. };
        let bar = rect(18., 15., (available - 20.).min(820.), 52.);
        let drag = ui.interact(
            rect(bar.right() + 1., 0., (available - bar.right()).max(0.), 68.),
            Id::new("title-drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ctx.send_viewport_cmd(Cmd::StartDrag)
        }
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if drag.double_clicked() {
            ctx.send_viewport_cmd(Cmd::Maximized(!maximized))
        }
        self.glass(&p, bar, 20, false);
        logo(&p, 39., 41.);
        text(&p, pos2(64., 41.), "USBscape", 18., true, pal.ink);
        p.line_segment(
            [pos2(168., 25.), pos2(168., 57.)],
            Stroke::new(1.0_f32, pal.line),
        );
        let nav = bar.right() - 399.;
        p.circle_stroke(pos2(190., 39.), 5., Stroke::new(1.4_f32, pal.sub));
        p.line_segment(
            [pos2(194., 43.), pos2(198., 47.)],
            Stroke::new(1.4_f32, pal.sub),
        );
        let response = ui.put(
            rect(208., 25., nav - 218., 32.),
            TextEdit::singleline(&mut self.search)
                .frame(false)
                .vertical_align(Align::Center)
                .hint_text(l.t("Search devices, ports…", "Szukaj urządzenia, portu…")),
        );
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
            self.page = Page::Map;
            response.request_focus()
        }
        if response.changed() && self.page != Page::History {
            self.page = Page::Map;
        }
        let mut x = nav;
        for (page, name, width) in [
            (Page::Map, l.t("Map", "Mapa"), 70.),
            (Page::Bench, l.t("Speed test", "Test prędkości"), 126.),
            (Page::History, l.t("History", "Historia"), 86.),
            (Page::Settings, l.t("Settings", "Ustawienia"), 110.),
        ] {
            if button(
                ui,
                ("page", name),
                rect(x, 21., width, 40.),
                name,
                false,
                page == self.page,
            )
            .clicked()
            {
                self.page = page;
            }
            x += width;
        }
        #[cfg(windows)]
        {
            for (i, s) in ["−", if maximized { "❐" } else { "□" }, "×"]
                .iter()
                .enumerate()
            {
                if button(
                    ui,
                    ("caption", i),
                    rect(w - 139. + 44. * i as f32, 18., 42., 39.),
                    s,
                    false,
                    false,
                )
                .clicked()
                {
                    match i {
                        0 => ctx.send_viewport_cmd(Cmd::Minimized(true)),
                        1 => ctx.send_viewport_cmd(Cmd::Maximized(!maximized)),
                        _ => {
                            if self.tray {
                                self.hide(&ctx)
                            } else {
                                self.quit(&ctx)
                            }
                        }
                    }
                }
            }
            if !maximized {
                let grip = ui
                    .interact(
                        rect(r.right() - 13., r.bottom() - 13., 13., 13.),
                        Id::new("resize"),
                        Sense::drag(),
                    )
                    .on_hover_cursor(CursorIcon::ResizeNwSe);
                if grip.drag_started() {
                    ctx.send_viewport_cmd(Cmd::BeginResize(ResizeDirection::SouthEast))
                }
            }
        }
        let mut top = 82.;
        if self.page == Page::Map {
            let pos = if available > bar.right() + 168. {
                pos2(bar.right() + 22., 24.)
            } else {
                top += 38.;
                pos2(18., 77.)
            };
            for (i, name) in [l.t("Simple", "Prosty"), l.t("Expert", "Ekspert")]
                .into_iter()
                .enumerate()
            {
                let r = Rect::from_min_size(pos + vec2(i as f32 * 76., 0.), vec2(72., 32.));
                let on = self.settings.expert == (i == 1);
                if button(ui, ("expert", i), r, name, false, false).clicked() {
                    self.settings.expert = i == 1;
                    self.map.fit = true
                }
                if on {
                    p.line_segment(
                        [
                            r.left_bottom() + vec2(8., 0.),
                            r.right_bottom() - vec2(8., 0.),
                        ],
                        Stroke::new(2.0_f32, pal.ink),
                    );
                }
            }
        }
        let bounds = rect(12., top, w - 20., r.height() - top);
        if self.replay {
            text(
                &p,
                pos2(w - 192., top - 6.),
                l.t("Replay · read-only", "Zapis · tylko odczyt"),
                12.,
                true,
                pal.warn,
            );
        }
        match self.page {
            Page::Map => self.map_view(ui, bounds),
            Page::Bench => self.benchmark(ui, bounds.shrink(12.)),
            Page::History => self.history_view(ui, bounds.shrink(18.)),
            Page::Settings => self.preferences(ui, bounds.shrink(18.)),
        }
    }
    pub fn can_eject(&self, d: &Device) -> bool {
        !self.replay
            && self.bench.active.is_none()
            && !d.id.instance.is_empty()
            && d.disk()
            && !d.id.volumes.iter().any(|v| v.system)
    }
    pub fn eject(&mut self, d: &Device) {
        if self.can_eject(d) {
            let _ = self.req.send(Request::Eject(d.id.instance.clone()));
        }
    }
    fn speed_bar(&self, ui: &mut Ui, s: Speed) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
        let w = r.width() / 5.;
        for (i, (label, speed)) in [
            ("12M", Speed::Full),
            ("480M", Speed::High),
            ("5G", Speed::Super),
            ("10G", Speed::Plus),
            ("20G", Speed::Dual),
        ]
        .iter()
        .enumerate()
        {
            let x = r.left() + w * i as f32;
            let bar = rect(x, r.top() + 5., w - 3., 7.);
            let active = s == *speed || s == Speed::Low && i == 0;
            ui.painter().rect_filled(
                bar,
                2,
                if *speed <= s || active {
                    color(s)
                } else {
                    self.pal.line
                },
            );
            if active {
                ui.painter().rect_stroke(
                    bar.expand(2.),
                    3,
                    Stroke::new(1.5_f32, self.pal.ink),
                    StrokeKind::Outside,
                );
            }
            text(
                ui.painter(),
                pos2(x, r.top() + 24.),
                label,
                11.,
                active,
                self.pal.sub,
            );
        }
    }
    pub fn inspector(&mut self, ui: &mut Ui, r: Rect, p: &Port, compact: bool) {
        let l = self.lang;
        let pal = self.pal;
        let ctx = ui.ctx().clone();
        let mut inner = r;
        if !compact {
            text(
                ui.painter(),
                r.min + vec2(0., 11.),
                if p.device.is_some() {
                    l.t("Selected device", "Zaznaczone urządzenie")
                } else {
                    l.t("USB port", "Port USB")
                },
                12.,
                true,
                pal.positive,
            );
            if button(
                ui,
                "close-side",
                rect(r.right() - 27., r.top() - 4., 30., 30.),
                "×",
                false,
                false,
            )
            .clicked()
            {
                self.select.clear()
            }
            inner.min.y += 29.;
        }
        if let Some(d) = &p.device
            && !d.id.volumes.is_empty()
        {
            inner.max.y -= 87.;
            if button(
                ui,
                "open-bench",
                rect(r.left(), r.bottom() - 81., r.width(), 43.),
                l.t("Test speed", "Testuj prędkość"),
                true,
                true,
            )
            .clicked()
            {
                self.open_test(&ctx, &p.key)
            }
            if self.can_eject(d)
                && button(
                    ui,
                    "eject",
                    rect(r.left(), r.bottom() - 34., r.width(), 34.),
                    l.t("Safely eject", "Wysuń bezpiecznie"),
                    false,
                    false,
                )
                .clicked()
            {
                self.eject(d)
            }
        }
        let mut side = area(ui, inner, "inspect");
        ScrollArea::vertical()
            .id_salt(&p.key)
            .show(&mut side, |ui| {
                if let Some(d) = &p.device {
                    ui.label(
                        RichText::new(&d.id.name)
                            .font(font(if compact { 20. } else { 24. }, true))
                            .color(pal.ink),
                    );
                    ui.label(RichText::new(self.port_name(p)).color(pal.sub));
                    ui.label(
                        RichText::new(self.diagnosis(d))
                            .font(font(14., true))
                            .color(if d.limited() || d.failed() {
                                pal.warn
                            } else {
                                pal.ink
                            }),
                    );
                    line(ui, l.t("Link", "Łącze"), d.speed.label());
                    if d.limited() {
                        line(
                            ui,
                            l.t("Device capability", "Możliwości"),
                            d.max_speed.label(),
                        );
                    }
                    self.speed_bar(ui, d.speed);
                    for v in &d.id.volumes {
                        line(
                            ui,
                            &format!("{}  {}  {}", v.drive, v.label, v.fs),
                            &size(v.total),
                        );
                        line(ui, l.t("Available", "Wolne"), &size(v.free));
                    }
                    if let Some(w) = self.details.get(&p.key).and_then(|d| d.power_ma) {
                        line(
                            ui,
                            l.t("Requested power", "Deklarowany pobór"),
                            &format!("{w} mA"),
                        );
                    }
                    if let Some(last) = self.history.iter().find(|r| r.device == d.key()) {
                        ui.separator();
                        ui.label(format!(
                            "{}  {}",
                            l.t("Last test", "Ostatni test"),
                            date(last.timestamp)
                        ));
                        ui.label(RichText::new(summary(&last.result)).font(font(19., true)));
                    }
                    if !compact {
                        ui.separator();
                        if ui
                            .selectable_label(
                                self.more,
                                l.t("Technical details", "Szczegóły techniczne"),
                            )
                            .clicked()
                        {
                            self.more = !self.more
                        }
                        if self.more {
                            line(ui, "VID:PID", &d.hardware_id());
                            line(
                                ui,
                                l.t("Class", "Klasa"),
                                &format!("{} · {:02X}", d.id.class, d.class),
                            );
                            line(ui, l.t("Manufacturer", "Producent"), &d.id.manufacturer);
                            line(
                                ui,
                                l.t("Driver", "Sterownik"),
                                &format!("{} {}", d.id.service, d.id.driver),
                            );
                            if d.failed() {
                                line(
                                    ui,
                                    l.t("Problem", "Problem"),
                                    &format!("{} / {}", d.id.problem, d.status),
                                )
                            }
                            for name in &d.id.interfaces {
                                ui.label(name);
                            }
                            ui.monospace(&d.id.instance);
                            if !d.descriptor.is_empty() {
                                ui.monospace(format!("{:02X?}", d.descriptor));
                            }
                            if let Some(x) = self.details.get(&p.key) {
                                if !x.serial.is_empty() {
                                    line(ui, "S/N", &x.serial);
                                }
                                if !x.product.is_empty() {
                                    ui.label(format!("{} {}", x.manufacturer, x.product));
                                }
                                if !x.config.is_empty() {
                                    ui.collapsing(l.t("Configuration", "Konfiguracja"), |ui| {
                                        ui.monospace(format!("{:02X?}", x.config));
                                    });
                                }
                            }
                            if ui.button(l.t("Copy VID:PID", "Kopiuj VID:PID")).clicked() {
                                ctx.copy_text(d.hardware_id())
                            }
                            if ui
                                .button(l.t("System devices", "Urządzenia systemowe"))
                                .clicked()
                            {
                                platform::manager()
                            }
                        }
                    }
                } else {
                    ui.heading(self.port_name(p));
                    ui.label(if p.error.is_some() {
                        l.t("Port unavailable", "Port niedostępny")
                    } else {
                        l.t("Free port", "Wolne gniazdo")
                    });
                }
                if !compact {
                    ui.separator();
                    ui.label(l.t("Port label", "Etykieta portu"));
                    ui.add(
                        TextEdit::singleline(&mut self.label)
                            .char_limit(64)
                            .desired_width(ui.available_width()),
                    );
                    if ui.button(l.t("Save label", "Zapisz etykietę")).clicked() {
                        self.label_port(
                            &p.key,
                            Label {
                                name: self.label.trim().into(),
                                position: self.labels.get(&p.key).and_then(|l| l.position),
                            },
                        );
                    }
                    if self.settings.expert {
                        ui.monospace(&p.key);
                        if let Some(n) = p.companion {
                            line(
                                ui,
                                l.t("Companion port", "Port towarzyszący"),
                                &n.to_string(),
                            );
                        }
                    }
                }
            });
    }
    pub fn flyout(&mut self, ui: &mut Ui) {
        let l = self.lang;
        let r = ui.max_rect();
        let pal = self.pal;
        let snap = self.snap.clone();
        let p = ui.painter().clone();
        self.glass(&p, r, 32, true);
        let ports = snap.ports();
        let n = ports.iter().filter(|v| v.device.is_some()).count();
        let alert = ports
            .iter()
            .filter_map(|p| Some((*p, p.device.as_ref()?)))
            .filter(|(_, d)| d.failed() || d.limited())
            .max_by_key(|(_, d)| d.failed());
        text(&p, pos2(35., 42.), "USBscape", 26., true, pal.ink);
        text(
            &p,
            pos2(36., 69.),
            &format!(
                "{} · {n}",
                l.t("Connected devices", "Podłączone urządzenia")
            ),
            13.,
            false,
            pal.sub,
        );
        if button(
            ui,
            "pin",
            rect(r.right() - 188., 26., 80., 34.),
            if self.pinned {
                l.t("Unpin", "Odepnij")
            } else {
                l.t("Pin", "Przypnij")
            },
            false,
            self.pinned,
        )
        .clicked()
        {
            self.pinned = !self.pinned;
        }
        if button(
            ui,
            "theme",
            rect(r.right() - 103., 26., 76., 34.),
            l.t("Theme", "Motyw"),
            false,
            false,
        )
        .clicked()
        {
            self.settings.theme = if pal.dark { Theme::Light } else { Theme::Dark }
        }
        if let Some((port, d)) = alert {
            let alert = rect(34., 92., r.width() - 68., 65.);
            p.rect_filled(rect(34., 92., 3., 64.), 1, ORANGE);
            cropped(
                &p,
                pos2(51., 107.),
                &d.id.name,
                15.,
                alert.width() - 36.,
                true,
                pal.ink,
            );
            cropped(
                &p,
                pos2(51., 134.),
                self.diagnosis(d),
                13.,
                alert.width() - 36.,
                false,
                pal.warn,
            );
            if hit(ui, "alert", alert, &d.id.name).clicked() {
                self.select(&port.key);
            }
        } else {
            text(
                &p,
                pos2(35., 114.),
                if snap.generation == 0 {
                    l.t("Scanning…", "Wykrywanie…")
                } else {
                    l.t("No speed warnings", "Brak ostrzeżeń o prędkości")
                },
                15.,
                true,
                pal.positive,
            )
        }
        let left = rect(32., 169., r.width() * 0.49, r.height() - 245.);
        let mut list = area(ui, left, "fly-list");
        ScrollArea::vertical().show(&mut list, |ui| {
            for h in &snap.roots {
                ui.label(RichText::new(&h.name).font(font(12., true)).color(pal.sub));
                self.fly_hub(ui, h, 0);
            }
            if n == 0 {
                ui.label(l.t("No devices detected.", "Nie wykryto urządzeń."));
            }
        });
        if let Some(p) = snap.find(&self.select) {
            self.inspector(
                ui,
                rect(
                    left.right() + 26.,
                    160.,
                    r.width() - left.right() - 60.,
                    r.height() - 226.,
                ),
                p,
                true,
            );
        } else {
            text(
                &p,
                pos2(left.right() + 31., 192.),
                l.t("Select a device", "Wybierz urządzenie"),
                15.,
                true,
                pal.ink,
            )
        }
        let mut footer = area(
            ui,
            rect(31., r.bottom() - 56., r.width() - 55., 48.),
            "footer",
        );
        footer.horizontal(|ui| {
            ui.checkbox(
                &mut self.settings.autostart,
                l.t("Start with Windows", "Uruchamiaj z systemem"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (page, name) in [
                    (Page::Map, l.t("Full map →", "Pełna mapa →")),
                    (Page::Settings, l.t("Settings", "Ustawienia")),
                    (Page::History, l.t("History", "Historia")),
                ] {
                    if ui.button(name).clicked() {
                        self.show(ui.ctx(), false);
                        self.page = page
                    }
                }
            });
        });
    }
    fn fly_hub(&mut self, ui: &mut Ui, hub: &usb_core::Hub, level: usize) {
        for port in &hub.ports {
            let Some(d) = &port.device else { continue };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
            let res = hit(ui, ("fly", &port.key), r, &d.id.name);
            if res.clicked() {
                self.select(&port.key)
            }
            let p = ui.painter();
            let selected = port.key == self.select;
            if selected || res.hovered() {
                p.rect_filled(r, 8, self.pal.hover.gamma_multiply(0.65));
            }
            let x = r.left() + level as f32 * 14. + 4.;
            let y = r.center().y;
            let c = if d.limited() { ORANGE } else { color(d.speed) };
            socket(p, rect(x, y - 6., 22., 12.), c, port.type_c);
            cropped(
                p,
                pos2(x + 31., y),
                &d.id.name,
                13.,
                r.right() - x - 116.,
                selected,
                self.pal.ink,
            );
            p.text(
                r.right_center() - vec2(5., 0.),
                Align2::RIGHT_CENTER,
                d.speed.label(),
                font(12., false),
                self.pal.sub,
            );
            if let Some(sub) = &d.hub {
                self.fly_hub(ui, sub, level + 1);
            }
        }
    }
    fn preferences(&mut self, ui: &mut Ui, r: Rect) {
        let l = self.lang;
        let mut child = area(ui, r, "prefs");
        ScrollArea::vertical().show(&mut child,|ui|{
            ui.heading(l.t("Settings","Ustawienia"));ui.add_space(12.);
            ui.horizontal_wrapped(|ui|{
                ui.label("Language / Język");
                ui.selectable_value(&mut self.settings.polish,false,"English");
                ui.selectable_value(&mut self.settings.polish,true,"Polski");
            });
            ui.horizontal_wrapped(|ui|{
                ui.label(l.t("Theme","Motyw"));
                for (v,s) in [(Theme::System,"System"),(Theme::Light,l.t("Light","Jasny")),(Theme::Dark,l.t("Dark","Ciemny"))]{ui.selectable_value(&mut self.settings.theme,v,s);}
            });
            ui.horizontal_wrapped(|ui|{
                ui.label(l.t("Effects","Efekty"));
                for (v,s) in [(Quality::Auto,"Auto"),(Quality::Glass,"Liquid Glass"),(Quality::Matte,l.t("Matte","Matowe")),(Quality::Flat,l.t("Flat","Płaskie"))]{ui.selectable_value(&mut self.settings.quality,v,s);}
            });
            ui.checkbox(&mut self.settings.motion,l.t("Animate connection changes","Animuj zmiany połączeń"));
            if self.tray{
                ui.separator();
                ui.checkbox(&mut self.settings.autostart,l.t("Start with Windows","Uruchamiaj z systemem"));
                ui.checkbox(&mut self.settings.notifications,l.t("Warn about device issues","Powiadamiaj o problemach"));
                ui.checkbox(&mut self.settings.prompt,l.t("Offer to test newly connected drives","Zaproponuj test po podłączeniu nośnika"));
                ui.horizontal(|ui|{
                    ui.label(l.t("Tray shortcut · Win + Shift +","Skrót panelu · Win + Shift +"));
                    ui.add(TextEdit::singleline(&mut self.settings.hotkey).desired_width(34.).char_limit(1));
                });
            }
            ui.separator();
            ui.checkbox(&mut self.map.case,l.t("Arrange ports on a case diagram","Rozmieść gniazda na schemacie obudowy"));
            if self.map.case{
                ui.label(l.t("Drag a port. Select one to edit its label on the map.","Przeciągnij port. Kliknij, aby zmienić jego etykietę na mapie."));
                let snap=self.snap.clone();
                let (r,_)=ui.allocate_exact_size(vec2(ui.available_width()-4.,360.),Sense::hover());
                ui.painter().rect(r,20,self.pal.card,Stroke::new(1.0_f32,self.pal.line),StrokeKind::Inside);
                let body=r.shrink2(vec2(69.,23.));
                for (i,port) in snap.ports().iter().enumerate(){
                    let mut lbl=self.labels.get(&port.key).cloned().unwrap_or_default();
                    let [x,y]=lbl.position.unwrap_or([(i%5) as f32/4.,(i/5) as f32/10.]);
                    let center=body.min+body.size()*vec2(x,y.min(1.));
                    let btn=Rect::from_center_size(center,vec2(132.,28.));
                    let res=ui.interact(btn,ui.make_persistent_id(("case",&port.key)),Sense::click_and_drag());
                    ui.painter().rect_filled(btn,8,self.pal.bg);
                    cropped(ui.painter(),btn.left_center()+vec2(5.,0.),&self.port_name(port),12.,120.,true,self.pal.ink);
                    if res.dragged()&&let Some(p)=res.interact_pointer_pos(){
                        let xy=((p-body.min)/body.size()).clamp(Vec2::ZERO,Vec2::splat(1.));
                        lbl.position=Some([xy.x,xy.y]);self.labels.insert(port.key.clone(),lbl.clone());
                    }
                    if res.drag_stopped(){self.label_port(&port.key,lbl);}
                    if res.clicked(){self.select(&port.key);self.page=Page::Map;}
                }
            }
            ui.separator();
            if let Some(db)=&self.store{
                ui.label(format!("USBscape {} · {}",env!("CARGO_PKG_VERSION"),db.dir.display()));
                ui.label(l.t("Diagnostics include device identifiers and drive labels. Nothing is sent automatically.","Diagnostyka zawiera identyfikatory urządzeń i etykiety dysków. Nic nie jest wysyłane automatycznie."));
                if ui.button(l.t("Export diagnostics ZIP","Eksportuj diagnostykę ZIP")).clicked()&&let Some(capture)=&self.capture{
                    match diagnostic(db,capture){Ok(p)=>self.diag_path=Some(p),Err(e)=>self.message=Some(e.to_string())}
                }
                if let Some(p)=&self.diag_path{ui.monospace(p.display().to_string());}
            }
            if self.tray&&ui.button(l.t("Quit USBscape","Zakończ USBscape")).clicked(){self.quit(ui.ctx())}
        });
    }
    fn history_view(&mut self, ui: &mut Ui, r: Rect) {
        let l = self.lang;
        let mut child = area(ui, r, "history");
        child.heading(l.t("Test history", "Historia testów"));
        child.label(l.t("Select a result to inspect its chart. Use the search field to compare drives and ports.","Wybierz wynik, aby zobaczyć wykres. Wyszukaj nośnik lub port, aby porównać pomiary."));
        if self.history.is_empty() {
            child.label(l.t("No measurements yet.", "Nie ma jeszcze pomiarów."));
        }
        ScrollArea::vertical().show(&mut child, |ui| {
            for record in &self.history {
                let label = self
                    .labels
                    .get(&record.port)
                    .map(|x| x.name.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&record.port);
                let filter = format!("{} {} {label} {}", record.name, record.device, record.port);
                if !filter.to_lowercase().contains(&self.search.to_lowercase()) {
                    continue;
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(date(record.timestamp));
                    ui.strong(&record.name);
                    ui.label(record.speed.label());
                    ui.label(profile(l, record.result.profile));
                    if ui.button(summary(&record.result)).clicked() && self.bench.active.is_none() {
                        self.bench.result = Some(record.clone());
                        self.bench.profile = record.result.profile;
                        self.bench.target = self
                            .snap
                            .volumes()
                            .into_iter()
                            .find(|(_, d, _)| d.key() == record.device)
                            .map(|(_, _, v)| v.guid.clone())
                            .unwrap_or_default();
                        self.bench.error = None;
                        self.page = Page::Bench;
                    }
                });
                ui.small(label);
            }
        });
    }
}
fn diagnostic(db: &Store, c: &Capture) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    use std::{fs, io::Write};
    let p = db.dir.join(format!("USBscape-{}.zip", storage::now()));
    let mut archive = zip::ZipWriter::new(fs::File::create_new(&p)?);
    let opt = zip::write::SimpleFileOptions::default();
    archive.start_file("usbscape.json", opt)?;
    serde_json::to_writer(&mut archive, c)?;
    archive.start_file("usbscape.log", opt)?;
    if let Ok(data) = fs::read(db.dir.join("usbscape.log")) {
        archive.write_all(&data)?
    }
    archive.finish()?;
    Ok(p)
}
fn summary(report: &Report) -> String {
    let mut v = Vec::new();
    for write in [false, true] {
        if let Some(m) = report.metrics.iter().find(|m| m.write == write) {
            v.push(format!("{} {:.1}", if write { "↑" } else { "↓" }, m.mbs));
        }
    }
    format!("{} MB/s", v.join("   "))
}
fn profile(l: Lang, p: Profile) -> &'static str {
    match p {
        Profile::Quick => l.t("Quick", "Szybki"),
        Profile::Standard => l.t("Standard", "Standardowy"),
        Profile::Capacity => l.t("Verify capacity", "Sprawdź pojemność"),
        Profile::Endurance => l.t("Endurance", "Wytrzymałość"),
        #[cfg(windows)]
        Profile::RawRead => l.t("Raw read · admin", "Odczyt surowy · admin"),
    }
}
impl App {
    fn benchmark(&mut self, ui: &mut Ui, r: Rect) {
        let l = self.lang;
        let pal = self.pal;
        let snap = self.snap.clone();
        let volumes = snap.volumes();
        let running = self.bench.active.is_some();
        let left = rect(
            r.left(),
            r.top(),
            (r.width() * 0.32).min(348.),
            r.height() - 68.,
        );
        let mut col = area(ui, left, "bench-options");
        if self.bench.target.is_empty()
            && let Some((_, _, v)) = volumes.first()
        {
            self.bench.target = v.guid.clone()
        }
        col.label(RichText::new(l.t("Speed test", "Test prędkości")).font(font(28., true)));
        col.add_space(11.);
        ScrollArea::vertical().show(&mut col,|ui|{
            ui.add_enabled_ui(!running,|ui|{
                ui.strong(l.t("Drive","Nośnik"));
                if volumes.is_empty(){ui.label(l.t("Connect a USB drive with a mounted volume.","Podłącz nośnik USB z zamontowanym woluminem."));}
                for (_,d,v) in &volumes{
                    if ui.radio_value(&mut self.bench.target,v.guid.clone(),format!("{} · {}",d.id.name,v.drive)).changed(){self.bench.result=None;self.bench.error=None;}
                    ui.small(format!("{} · {} · {} {}",d.speed.label(),v.fs,size(v.free),l.t("free","wolne")));
                    ui.separator();
                }
                ui.add_space(10.);ui.strong(l.t("Profile","Rodzaj testu"));
                for (pr,sub) in [
                    (Profile::Quick,"SEQ1M Q8 · 256 MiB"),
                    (Profile::Standard,"SEQ1M Q8/Q1 · RND4K Q32/Q1 · 1 GiB"),
                    (Profile::Endurance,l.t("Continuous write · up to 20 min","Ciągły zapis · do 20 min")),
                    (Profile::Capacity,l.t("Write and verify available space","Zapis i weryfikacja wolnego miejsca")),
                    #[cfg(windows)](Profile::RawRead,l.t("Read-only · 256 MiB","Tylko odczyt · 256 MiB"))
                ]{
                    if ui.radio_value(&mut self.bench.profile,pr,profile(l,pr)).changed(){self.bench.result=None;self.bench.error=None;}
                    ui.small(sub);ui.separator();
                }
            });
            ui.label(l.t("File tests create their own temporary files. Back up important data first.","Testy plikowe tworzą własne pliki tymczasowe. Najpierw wykonaj kopię ważnych danych."));
        });
        let start = rect(left.left(), r.bottom() - 52., left.width(), 46.);
        let selected = volumes
            .iter()
            .find(|(_, _, v)| v.guid == self.bench.target)
            .copied();
        if let Some((_, stop)) = &self.bench.active {
            if button(
                ui,
                "stop",
                start,
                l.t("Cancel test", "Przerwij test"),
                true,
                true,
            )
            .clicked()
            {
                stop.store(true, Ordering::Relaxed);
            }
        } else if self.replay || selected.is_none() {
            ui.painter().rect_filled(start, 13, pal.line);
            ui.painter().text(
                start.center(),
                Align2::CENTER_CENTER,
                if self.replay {
                    l.t("Read-only replay", "Odtwarzanie zapisu")
                } else {
                    l.t("Select a drive", "Wybierz nośnik")
                },
                font(14., true),
                pal.ink,
            );
        } else if button(
            ui,
            "start",
            start,
            l.t("Start test", "Rozpocznij test"),
            true,
            true,
        )
        .clicked()
            && let Some((p, d, v)) = selected
        {
            let profile = self.bench.profile;
            match profile.bytes(v.free) {
                _ if v.system => self.bench.error = Some(Failure::System),
                Err(e) => self.bench.error = Some(e),
                Ok(bytes) => {
                    let record = Record {
                        device: d.key(),
                        port: p.key.clone(),
                        name: d.id.name.clone(),
                        speed: d.speed,
                        result: Report {
                            profile,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    self.bench.consent = Some(Consent {
                        target: TestTarget {
                            volume: v.clone(),
                            record,
                        },
                        bytes,
                        typed: String::new(),
                        checked: false,
                    });
                }
            }
        }
        let mut right = area(
            ui,
            rect(
                left.right() + 42.,
                r.top(),
                r.right() - left.right() - 48.,
                r.height(),
            ),
            "bench-result",
        );
        ScrollArea::vertical().show(&mut right, |ui| {
            if let Some(err) = &self.bench.error {
                let msg = match err {
                    Failure::Cancelled => l.t("Test cancelled.", "Test przerwany."),
                    Failure::System => l.t(
                        "System drives are excluded.",
                        "Dyski systemowe są wykluczone.",
                    ),
                    Failure::Changed => l.t(
                        "The drive changed. Refresh and select it again.",
                        "Nośnik się zmienił. Odśwież i wybierz go ponownie.",
                    ),
                    Failure::Space => l.t(
                        "Not enough free space. Refresh or change profile.",
                        "Brakuje miejsca. Odśwież lub zmień profil.",
                    ),
                    Failure::Unsupported => l.t(
                        "Unsupported sector or filesystem.",
                        "Nieobsługiwany sektor lub system plików.",
                    ),
                    Failure::Corrupt(_) => l.t(
                        "Verification failed. Back up this drive.",
                        "Błąd weryfikacji. Zrób kopię nośnika.",
                    ),
                    Failure::Io(_) => l.t(
                        "I/O failed. Check access and the connection.",
                        "Błąd operacji dyskowej. Sprawdź dostęp i połączenie.",
                    ),
                };
                ui.colored_label(pal.warn, msg);
                if matches!(err, Failure::Corrupt(_) | Failure::Io(_)) {
                    ui.collapsing(l.t("More", "Więcej"), |ui| {
                        ui.monospace(format!("{err:?}"));
                    });
                }
            }
            let mut speed = selected.map(|(_, d, _)| d.speed).unwrap_or_default();
            if running {
                if let Some(p) = &self.bench.progress {
                    let phase = match p.phase {
                        Phase::Prepare => l.t("Preparing", "Przygotowanie"),
                        Phase::Warmup => l.t("Warm-up", "Rozgrzewka"),
                        Phase::Write => l.t("Writing", "Zapis"),
                        Phase::Read => l.t("Reading", "Odczyt"),
                        Phase::Verify => l.t("Verifying", "Weryfikacja"),
                    };
                    ui.heading(format!("{phase} · {} KiB Q{}", p.block / 1024, p.queue));
                    ui.add(ProgressBar::new(p.fraction).show_percentage());
                }
                if let Some(s) = self.bench.samples.last() {
                    ui.label(RichText::new(format!("{:.1} MB/s", s.mbs)).font(font(34., true)));
                }
            } else if let Some(result) = &self.bench.result {
                speed = result.speed;
                let report = &result.result;
                let (title, c) = match report.grade(speed) {
                    _ if report.profile == Profile::Capacity => {
                        (l.t("Verified", "Zweryfikowano"), pal.positive)
                    }
                    Grade::Fast => (l.t("Fast.", "Szybki."), pal.positive),
                    Grade::Average => (l.t("Average.", "Przeciętny."), pal.ink),
                    Grade::Slow => (l.t("Slow.", "Wolny."), pal.warn),
                    Grade::Unknown => (l.t("Finished", "Zakończono"), pal.ink),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(title).font(font(36., true)).color(c));
                    ui.heading(&result.name);
                });
                ui.label(format!(
                    "{} · {} · {} · {}",
                    date(result.timestamp),
                    speed.label(),
                    size(report.bytes),
                    profile(l, report.profile)
                ));
                ui.small(&result.port);
                ui.horizontal_wrapped(|ui| {
                    for metric in &report.metrics {
                        ui.vertical(|ui| {
                            ui.set_width(148.);
                            let mode = if metric.write {
                                l.t("Write", "Zapis")
                            } else {
                                l.t("Read", "Odczyt")
                            };
                            ui.strong(format!(
                                "{mode} · {} Q{}",
                                if metric.block == 4096 { "4K" } else { "1M" },
                                metric.queue
                            ));
                            ui.label(
                                RichText::new(format!("{:.1}", metric.mbs)).font(font(26., true)),
                            );
                            ui.small(format!("MB/s · {:.0} IOPS", metric.iops));
                            ui.small(format!("min {:.1} · max {:.1}", metric.min, metric.max));
                        });
                    }
                });
            } else if let Some((_, d, v)) = selected {
                ui.heading(&d.id.name);
                ui.label(format!(
                    "{} · {} · {}",
                    v.drive,
                    size(v.total),
                    d.speed.label()
                ));
                ui.label(self.diagnosis(d));
            } else {
                ui.heading(l.t("Transfer rate", "Prędkość transferu"));
            }
            ui.add_space(14.);
            ui.horizontal(|ui| {
                ui.strong(l.t("Speed over time", "Prędkość w czasie"));
                ui.colored_label(BLUE, l.t("Read", "Odczyt"));
                ui.colored_label(pal.positive, l.t("Write", "Zapis"));
                ui.toggle_value(&mut self.map.lens, "2×");
            });
            let samples = self
                .bench
                .result
                .as_ref()
                .map(|r| &r.result.samples)
                .unwrap_or(&self.bench.samples);
            chart(ui, samples, speed, pal, self.map.lens);
            ui.add_space(14.);
            let id = self
                .bench
                .result
                .as_ref()
                .map(|r| r.device.clone())
                .or_else(|| selected.map(|(_, d, _)| d.key()));
            if let Some(key) = id {
                ui.strong(l.t("Same drive across ports", "Ten sam nośnik w innych portach"));
                for record in self.history.iter().filter(|r| r.device == key).take(6) {
                    let name = self
                        .labels
                        .get(&record.port)
                        .map(|p| p.name.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&record.port);
                    line(
                        ui,
                        name,
                        &format!("{} · {}", record.speed.label(), summary(&record.result)),
                    );
                }
            }
        });
    }
    pub fn dialogs(&mut self, ctx: &Context) {
        let l = self.lang;
        if let Some(mut c) = self.bench.consent.take() {
            let mut action = None;
            egui::Modal::new(Id::new("consent")).show(ctx,|ui|{
                ui.set_width(426.);
                let raw=c.target.record.result.profile.raw();
                ui.heading(if raw{l.t("Confirm raw read","Potwierdź odczyt surowy")}else{l.t("Allow temporary writes?","Zezwolić na zapis plików tymczasowych?")});
                ui.label(format!("{} · {} · {} · {}",c.target.record.name,c.target.volume.drive,c.target.volume.label,size(c.bytes)));
                ui.label(profile(l,c.target.record.result.profile));
                if raw{
                    ui.label(l.t("Administrator access required. Type the exact device name to read from the physical disk.","Wymagany administrator. Wpisz dokładną nazwę urządzenia, aby czytać z fizycznego dysku."));
                    ui.text_edit_singleline(&mut c.typed);
                }else{
                    ui.label(l.t("The test will write to this volume and remove its temporary files. Repeated passes write more data than the file size. Counterfeit or faulty drives can corrupt existing data. Back up your files first.","Test zapisze dane na tym woluminie i usunie pliki tymczasowe. Kilka przebiegów zapisuje więcej niż rozmiar pliku. Uszkodzony lub podrobiony nośnik może zniszczyć istniejące dane. Najpierw zrób kopię plików."));
                }
                ui.checkbox(&mut c.checked,l.t("I confirm this drive and test","Potwierdzam wybór nośnika i testu"));
                ui.horizontal(|ui|{
                    if ui.button(l.t("Cancel","Anuluj")).clicked(){action=Some(false)}
                    if ui.add_enabled(c.checked&&(!raw||c.typed==c.target.record.name),Button::new(l.t("Run test","Uruchom test"))).clicked(){action=Some(true)}
                });
            });
            match action {
                Some(true) => self.start_test(ctx, c),
                Some(false) => {}
                None => self.bench.consent = Some(c),
            }
        } else if let Some(msg) = self.message.clone() {
            Window::new("USBscape")
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.set_max_width(400.);
                    ui.label(msg);
                    if ui.button("OK").clicked() {
                        self.message = None;
                    }
                });
        }
    }
}
fn chart(ui: &mut Ui, samples: &[Sample], speed: Speed, pal: Palette, magnify: bool) {
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 244.), Sense::hover());
    let p = ui.painter().with_clip_rect(outer);
    let r = outer.shrink2(vec2(47., 26.));
    let limit = speed.reference_mbs() as f32;
    let max = samples.iter().map(|s| s.mbs).fold(limit.max(1.), f32::max) * 1.12;
    let time = samples.last().map(|s| s.second.max(1.)).unwrap_or(60.);
    let point = |s: &Sample| {
        pos2(
            r.left() + r.width() * s.second / time,
            r.bottom() - r.height() * s.mbs / max,
        )
    };
    for i in 0..=4 {
        let t = i as f32 / 4.;
        let y = r.bottom() - r.height() * t;
        let x = r.left() + t * r.width();
        p.line_segment(
            [pos2(r.left(), y), pos2(r.right(), y)],
            Stroke::new(1.0_f32, pal.line),
        );
        p.text(
            pos2(r.left() - 6., y),
            Align2::RIGHT_CENTER,
            format!("{:.0}", t * max),
            font(11., false),
            pal.sub,
        );
        text(
            &p,
            pos2(x - 8., r.bottom() + 15.),
            &format!("{:.0} s", t * time),
            11.,
            false,
            pal.sub,
        );
    }
    if limit > 0. {
        let y = r.bottom() - r.height() * limit / max;
        p.extend(Shape::dashed_line(
            &[pos2(r.left(), y), pos2(r.right(), y)],
            Stroke::new(1.0_f32, pal.sub),
            5.,
            5.,
        ));
        p.text(
            pos2(r.right(), y - 5.),
            Align2::RIGHT_BOTTOM,
            format!("{} ≈ {limit} MB/s", speed.label()),
            font(11., false),
            pal.sub,
        );
    }
    let stride = (samples.len() / r.width().max(1.) as usize).max(1);
    let mut prev = None;
    for s in samples.iter().step_by(stride) {
        let pt = point(s);
        let c = if s.write { pal.positive } else { BLUE };
        if let Some((a, write)) = prev
            && write == s.write
        {
            p.add(Shape::convex_polygon(
                vec![a, pt, pos2(pt.x, r.bottom()), pos2(a.x, r.bottom())],
                c.gamma_multiply(0.13),
                Stroke::NONE,
            ));
            p.line_segment([a, pt], Stroke::new(2.0_f32, c));
        } else {
            p.circle_filled(pt, 3., c);
        }
        prev = Some((pt, s.write));
    }
    if magnify {
        crate::map::lens(ui, outer)
    }
    if let Some(v) = ui.ctx().pointer_hover_pos().filter(|v| r.contains(*v))
        && let Some(s) = samples.iter().min_by(|a, b| {
            (point(a).x - v.x)
                .abs()
                .total_cmp(&(point(b).x - v.x).abs())
        })
    {
        p.text(
            pos2(v.x.clamp(r.left() + 60., r.right() - 60.), r.top()),
            Align2::CENTER_BOTTOM,
            format!("{:.1} s · {:.1} MB/s", s.second, s.mbs),
            font(12., true),
            pal.ink,
        );
    }
}
