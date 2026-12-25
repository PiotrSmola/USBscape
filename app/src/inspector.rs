//! The right-hand pane: a device, a free socket, or the port assistant.
use crate::{art::*, icons::*, theme::*, widgets::*, *};
use egui::*;
use usb_core::{Device, Kind, Port};

impl App {
    pub fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        let snap = self.snap.clone();
        let (l, pal) = (self.lang, self.pal);
        let port = snap.find(&self.select);
        let x = rect(r.right() - 26., r.top() - 8., 36., 36.);
        if icon_button(ui, Icon::Close, x, l.t("Close", "Zamknij"), false, pal).clicked() {
            if port.is_none() {
                self.map.quiet = true
            }
            self.select.clear();
            return;
        }
        let body = r;
        match port {
            None => self.assistant(ui, body),
            Some(p) => match &p.device {
                Some(d) if self.technical => self.technical(ui, body, p, d),
                Some(d) => self.plugged(ui, body, p, d),
                None => self.socket(ui, body, p),
            },
        }
    }
    fn heading(&self, p: &Painter, r: Rect, y: f32, name: &str, note: &str) -> f32 {
        let pal = self.pal;
        let mut job = text::LayoutJob::default();
        let format = TextFormat {
            font_id: font(25., true),
            color: pal.ink,
            extra_letter_spacing: -0.6,
            line_height: Some(28.),
            ..Default::default()
        };
        job.append(name, 0., format);
        job.wrap = text::TextWrapping {
            max_width: r.width() - 30.,
            max_rows: 2,
            ..Default::default()
        };
        let g = p.layout_job(job);
        let h = g.size().y;
        p.galley(pos2(r.left(), y), g, pal.ink);
        cropped(
            p,
            pos2(r.left(), y + h + 11.),
            note,
            13.,
            r.width(),
            false,
            pal.sub,
        );
        y + h + 22.
    }
    fn plugged(&mut self, ui: &mut Ui, r: Rect, port: &Port, d: &Device) {
        let (l, pal) = (self.lang, self.pal);
        let drive = !d.id.volumes.is_empty();
        let foot = r.bottom() - 8.;
        let more = l.t("Technical details", "Szczegóły techniczne");
        if link_right(ui, "more", pos2(r.right(), foot), more, pal.ink).clicked() {
            self.technical = true
        }
        let mut bottom = foot - 26.;
        let gear = gear::Test::of(d.kind()).filter(|_| !d.failed());
        if drive || gear.is_some() {
            let name = match drive {
                true => l.t("Test speed", "Testuj prędkość"),
                false => l.t("Test this device", "Przetestuj urządzenie"),
            };
            let area = rect(r.left(), foot - 74., r.width(), 46.);
            if primary(ui, "test", area, name, pal) {
                if drive {
                    self.open_test(&port.key)
                } else {
                    self.open_gear(&port.key)
                }
            }
            if self.can_eject(d) {
                let name = self.eject_name(d);
                let at = pos2(r.left(), foot);
                if link(ui, "eject", at, name, pal.ink).clicked() {
                    self.eject(d)
                }
            }
            bottom = area.top() - 12.;
        }
        let area = Rect::from_min_max(r.min, pos2(r.right(), bottom));
        let tip = self.verdict(port, d);
        let good = !d.failed() && !self.advice.iter().any(|a| a.subject() == port.key);
        scroll(ui, "device", area, |ui, r| {
            let p = ui.painter().clone();
            let place = self.whereabouts(port, d);
            // Smaller where the pane is short, so that the facts stay in view.
            let size = if area.height() < 640. { 104. } else { 150. };
            let at = r.min + vec2(size * 0.45, size * 0.33);
            device(&p, d, at, size);
            let top = r.top() + size * 0.74;
            let mut y = self.heading(&p, r, top, &d.id.name, &place) + 18.;
            let c = if good { pal.ink } else { pal.warn };
            y += para(&p, pos2(r.left(), y), &tip.title, 15., true, r.width(), c) + 2.;
            y += para(
                &p,
                pos2(r.left(), y),
                &tip.body,
                13.,
                false,
                r.width(),
                pal.sub,
            ) + 6.;
            if let Some(n) = self.dropouts(&d.key()) {
                let times = l.plural(n, ["time", "times"], ["raz", "razy", "razy"]);
                let s = if l.0 {
                    format!(
                        "W ostatniej godzinie rozłączył się {times}. Sprawdź kabel albo inny port."
                    )
                } else {
                    format!(
                        "Disconnected {times} in the last hour. Check the cable or try another port."
                    )
                };
                y += para(&p, pos2(r.left(), y), &s, 13., true, r.width(), pal.warn) + 6.;
            }
            if d.kind() == Kind::Card {
                y += 14.
            } else {
                let bar = rect(r.left(), y + 8., r.width(), 44.);
                let most = if d.limited() { d.max_speed } else { d.speed };
                speed_cable(&p, bar, d.speed, most, pal);
                y += 70.;
            }
            let many = d.id.volumes.len() > 1;
            for v in &d.id.volumes {
                let label = match v.label.as_str() {
                    "" if many => &v.drive,
                    s => s,
                };
                y = self.room(&p, r, y, label, [v.free, v.total]);
                // The exact numbers, for whoever counts bytes.
                let used = v.total.saturating_sub(v.free);
                let part = 100. * used as f64 / v.total.max(1) as f64;
                let s = format!("{} {}, {part:.0}%", l.t("used", "zajęte"), l.size(used));
                let exact = format!("{} B", l.thousands(v.free));
                let w = right(&p, pos2(r.right(), y), &exact, 12., false, pal.sub);
                let left = pos2(r.left(), y);
                cropped(&p, left, &s, 12., r.width() - w - 10., false, pal.sub);
                y += 20.;
            }
            let mut rows = Vec::new();
            if let Some(c) = &d.id.card {
                let kind = format!("{} {}", c.kind, c.class);
                rows.push((l.t("Card", "Karta"), kind.trim().into()));
                if !c.made.is_empty() {
                    rows.push((l.t("Made in", "Wyprodukowana"), c.made.clone()));
                }
            }
            let mut systems: Vec<_> = d.id.volumes.iter().map(|v| v.fs.as_str()).collect();
            systems.dedup();
            if !systems.is_empty() {
                rows.push((l.t("File system", "System plików"), systems.join(", ")));
            }
            for part in &d.id.parts {
                let name = match part.fs.as_str() {
                    "" => l.t("unknown", "nieznany"),
                    s => s,
                };
                let title = match part.label.as_str() {
                    "" => l.t("Partition not opened", "Partycja nieotwarta"),
                    s => s,
                };
                rows.push((title, format!("{name}, {}", l.size(part.size))));
            }
            if let Some(com) = d.serial_port() {
                rows.push((l.t("Serial port", "Port szeregowy"), com.into()));
            }
            if let Some(h) = &d.hub {
                let known: Vec<u32> = h
                    .ports
                    .iter()
                    .filter_map(|p| self.power(&p.key).map(u32::from))
                    .collect();
                if !known.is_empty() {
                    let (used, of) = (known.iter().sum::<u32>(), l.t("of", "z"));
                    let what = l.t("Declared by devices", "Deklarują urządzenia");
                    rows.push((what, format!("{used} {of} {} mA", h.budget())));
                }
            } else if let Some(ma) = self.power(&port.key) {
                rows.push(l.current(d.kind(), ma));
            }
            for (k, v) in &rows {
                y = row(&p, r, y, k, v, pal);
            }
            if let Some((s, c)) = self.health_note(port) {
                let name = l.t("Condition of the disk", "Stan dysku");
                text(&p, pos2(r.left(), y + 14.), name, 13.5, false, pal.sub);
                if link_right(ui, "health", pos2(r.right(), y + 14.), &s, c).clicked() {
                    self.open_health(&port.key)
                }
                y += 28.;
            }
            let last = self.history.iter().find(|t| t.device == d.key());
            if let Some(t) = last {
                y = self.last_test(&p, r, y + 8., t);
            }
            y = self.name_port(ui, r, y + 8., port);
            y = self.join_port(ui, r, y, port);
            if let Some(node) = self.node(d) {
                let s = if cfg!(windows) {
                    l.t("Open in Device Manager", "Otwórz w Menedżerze urządzeń")
                } else {
                    l.t("Open its system folder", "Otwórz folder systemowy")
                };
                if link(ui, "manage", pos2(r.left(), y + 10.), s, pal.ink).clicked() {
                    platform::properties(node)
                }
                y += 30.;
            }
            y - r.top()
        });
    }
    /// How much is left on a drive, with a bar for how full it is.
    pub fn room(&self, p: &Painter, r: Rect, y: f32, label: &str, space: [u64; 2]) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let mut name = format!("{} {}", l.size(space[0]), l.t("free", "wolnego"));
        if !label.is_empty() {
            name = format!("{label}: {name}");
        }
        let of = format!("{} {}", l.t("of", "z"), l.size(space[1]));
        let w = right(p, pos2(r.right(), y + 9.), &of, 13., false, pal.sub);
        let room = r.width() - w - 10.;
        cropped(p, pos2(r.left(), y + 9.), &name, 13.5, room, true, pal.ink);
        fullness(p, rect(r.left(), y + 22., r.width(), 9.), space, pal);
        y + 42.
    }
    /// Two large numbers from the latest test.
    pub fn last_test(&self, p: &Painter, r: Rect, mut y: f32, t: &Record) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let title = format!(
            "{}, {}",
            l.t("Last test", "Ostatni test"),
            l.when(t.timestamp)
        );
        cropped(
            p,
            pos2(r.left(), y + 8.),
            &title,
            12.,
            r.width(),
            true,
            pal.sub,
        );
        y += 36.;
        let mut x = r.left();
        for (write, name) in [
            (false, l.t("MB/s read", "MB/s odczyt")),
            (true, l.t("MB/s write", "MB/s zapis")),
        ] {
            let Some(m) = t.result.metrics.iter().find(|m| m.write == write) else {
                continue;
            };
            let w = text(p, pos2(x, y), &l.rate(m.mbs), 31., true, pal.ink);
            let w = w.max(text(p, pos2(x, y + 26.), name, 12., false, pal.sub));
            x += w + 28.;
        }
        y + 42.
    }
    fn name_port(&mut self, ui: &mut Ui, r: Rect, y: f32, port: &Port) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let title = l.t("Port name", "Nazwa portu");
        text(
            ui.painter(),
            pos2(r.left(), y + 10.),
            title,
            12.,
            true,
            pal.sub,
        );
        let hint = l.t("for example: front, monitor", "na przykład: przód, monitor");
        let area = rect(r.left(), y + 20., r.width() - 8., 28.);
        let res = field(ui, "port-name", area, &mut self.label, hint, pal);
        if res.lost_focus() {
            let old = self.labels.get(&port.key).cloned().unwrap_or_default();
            let name = self.label.trim().to_owned();
            if name != old.name {
                self.label_port(&port.key, storage::Label { name, ..old })
            }
        }
        y + 56.
    }
    /// What the system calls this device, when it has a page of its own.
    fn node<'a>(&self, d: &'a Device) -> Option<&'a str> {
        let node = if cfg!(windows) {
            &d.id.instance
        } else {
            &d.id.node
        };
        Some(node.as_str()).filter(|n| !n.is_empty() && !self.replay)
    }
    /// Some boards do not say which two ports are one socket. Their owner can.
    fn join_port(&mut self, ui: &mut Ui, r: Rect, mut y: f32, port: &Port) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let pair = self.labels.get(&port.key).and_then(|l| l.pair.as_ref());
        if let Some(n) = port.companion.filter(|_| pair.is_some()) {
            let s = match l.0 {
                true => format!("Połączony z portem {n}."),
                false => format!("Joined with port {n}."),
            };
            let w = text(&p, pos2(r.left(), y + 10.), &s, 13., false, pal.sub);
            let at = pos2(r.left() + w + 12., y + 10.);
            if link(ui, "split", at, l.t("Split", "Rozdziel"), pal.ink).clicked() {
                self.pair(&port.key, None)
            }
            return y + 32.;
        }
        let snap = self.snap.clone();
        let mut all = snap.halves(&port.key);
        // Two devices cannot be in one socket.
        all.retain(|p| port.device.is_none() || p.device.is_none());
        if all.is_empty() {
            return y;
        }
        let name = if self.joining {
            l.t("Leave it as it is", "Zostaw tak, jak jest")
        } else {
            l.t("Join with another port", "Połącz z innym portem")
        };
        if link(ui, "join", pos2(r.left(), y + 10.), name, pal.ink).clicked() {
            self.joining = !self.joining
        }
        y += 28.;
        if !self.joining {
            return y;
        }
        let s = l.t(
            "One fast socket can show up as two ports, one for USB 2 and one for USB 3. To find the other half, plug a USB 3 stick into this socket and then something slow, like a mouse. The ports they appear in belong together.",
            "Jedno szybkie gniazdo potrafi być widoczne jako dwa porty, osobno dla USB 2 i USB 3. Żeby znaleźć drugą połowę, wepnij w to gniazdo pendrive USB 3, a potem coś wolnego, na przykład myszkę. Porty, w których się pojawią, to jedno gniazdo.",
        );
        y += para(&p, pos2(r.left(), y), s, 12.5, false, r.width(), pal.sub) + 8.;
        let used = |p: &Port| self.log.iter().find(|e| e.port == p.key);
        all.sort_by_key(|p| std::cmp::Reverse(used(p).map(|e| e.timestamp)));
        let rows: Vec<_> = all
            .iter()
            .map(|p| {
                let kind = if p.usb3 { "USB 3" } else { "USB 2" };
                let what = match (&p.device, used(p)) {
                    (Some(d), _) => d.id.name.clone(),
                    (_, Some(e)) => format!("{}, {}", e.name, l.when(e.timestamp)),
                    _ => l.t("free", "wolny").into(),
                };
                let name = self.port_name(p);
                (p.key.clone(), name, format!("{kind}, {what}"))
            })
            .collect();
        for (key, name, note) in rows {
            let area = rect(r.left() - 8., y, r.width() + 8., 46.);
            let id = ("half", &key);
            if choice(ui, id, area, area, false, [&name, &note], pal.sub, pal) {
                self.pair(&port.key, Some(&key));
                return y;
            }
            y += 48.;
        }
        y + 6.
    }
    fn socket(&mut self, ui: &mut Ui, r: Rect, port: &Port) {
        scroll(ui, "socket", r, |ui, r| self.free(ui, r, port))
    }
    fn free(&mut self, ui: &mut Ui, r: Rect, port: &Port) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let form = self.form(port);
        let kind = if form == Form::C { "USB-C" } else { "USB-A" };
        let mut y = self.heading(&p, r, r.top(), &self.port_name(port), kind) + 22.;
        let at = rect(r.left() + 1., y, 124., 54.);
        socket(&p, at, Plugged::Nothing(port.usb3), form, pal);
        y += 74.;
        let (title, body) = if let Some(e) = port.error {
            let s = l.t(
                "The hub did not answer for this port.",
                "Hub nie odpowiedział dla tego portu.",
            );
            (
                l.t("No access.", "Brak dostępu.").to_owned(),
                format!("{s} ({e})"),
            )
        } else if port.usb4 || port.hub_path.starts_with("thunderbolt/") {
            (
                if port.usb4 {
                    l.t("USB4 port.", "Port USB4.").into()
                } else {
                    l.t("Thunderbolt port.", "Port Thunderbolt.").into()
                },
                l.t(
                    "For docks, monitors and the fastest drives. Takes USB devices as well.",
                    "Dla stacji dokujących, monitorów i najszybszych dysków. Przyjmie też zwykłe USB.",
                )
                .into(),
            )
        } else if port.usb3 {
            (
                l.t("Fast port.", "Szybki port.").into(),
                l.t(
                    "Supports USB 3. A good place for drives and capture cards.",
                    "Obsługuje USB 3. Dobre miejsce dla dysków i kart przechwytywania.",
                )
                .into(),
            )
        } else if port.unpaired {
            (
                l.t("Speed not known.", "Nieznana prędkość.").into(),
                l.t(
                    "A USB 2 port, or the slow half of a fast one. This computer does not report which.",
                    "To port USB 2 albo wolniejsza połowa szybkiego gniazda. Komputer tego nie podaje.",
                )
                .into(),
            )
        } else {
            (
                l.t("USB 2 port.", "Port USB 2.").into(),
                l.t(
                    "Up to 480 Mb/s. Enough for a mouse, keyboard or printer.",
                    "Do 480 Mb/s. Wystarczy dla myszy, klawiatury i drukarki.",
                )
                .into(),
            )
        };
        y += para(&p, pos2(r.left(), y), &title, 15., true, r.width(), pal.ink) + 2.;
        y += para(&p, pos2(r.left(), y), &body, 13., false, r.width(), pal.sub) + 14.;
        if let Some(a) = self
            .advice
            .iter()
            .find(|a| a.target() == Some(port.key.as_str()))
            && let Some(tip) = self.callout(a)
        {
            y += para(
                &p,
                pos2(r.left(), y),
                &tip.title,
                13.5,
                true,
                r.width(),
                pal.speed_text(usb_core::Speed::Super),
            ) + 14.;
        }
        y = self.name_port(ui, r, y, port);
        y = self.join_port(ui, r, y, port);
        let hub = usb_core::hub_instance(&port.hub_path);
        if let Some(hub) = hub.filter(|_| cfg!(windows) && !self.replay) {
            let s = l.t("Its hub in Device Manager", "Hub w Menedżerze urządzeń");
            if link(ui, "manage", pos2(r.left(), y + 10.), s, pal.ink).clicked() {
                platform::properties(&hub)
            }
            y += 30.;
        }
        if self.settings.expert {
            y += 10.;
            if let Some(n) = port.companion {
                let k = l.t("Second half of the socket", "Druga połowa gniazda");
                y = row(&p, r, y, k, &n.to_string(), pal);
            }
            y += 8.;
            y += para(
                &p,
                pos2(r.left(), y),
                &port.key,
                11.5,
                false,
                r.width(),
                pal.faint,
            );
        }
        y + 16. - r.top()
    }
    fn technical(&mut self, ui: &mut Ui, r: Rect, port: &Port, d: &Device) {
        let (l, pal) = (self.lang, self.pal);
        let foot = r.bottom() - 8.;
        let back = l.t("Back", "Wróć");
        if link(ui, "back", pos2(r.left(), foot), back, pal.ink).clicked() {
            self.technical = false
        }
        let name = if cfg!(windows) {
            l.t("Device Manager", "Menedżer urządzeń")
        } else {
            l.t("System info", "Informacje systemowe")
        };
        if link_right(ui, "manager", pos2(r.right(), foot), name, pal.ink).clicked() {
            match self.node(d) {
                Some(node) => platform::properties(node),
                None => platform::manager(),
            }
        }
        let area = Rect::from_min_max(r.min, pos2(r.right(), foot - 24.));
        let facts = self.details.get(&port.key).cloned().unwrap_or_default();
        scroll(ui, "technical", area, |ui, r| {
            let p = ui.painter().clone();
            let place = self.whereabouts(port, d);
            let mut y = self.heading(&p, r, r.top(), &d.id.name, &place) + 12.;
            let bcd = d
                .descriptor
                .get(2..4)
                .map(|b| format!("{:x}.{:02x}", b[1], b[0]));
            let rows = [
                ("VID:PID", d.hardware_id()),
                (l.t("Kind", "Rodzaj"), l.kind(d.kind()).into()),
                (
                    l.t("Class", "Klasa"),
                    format!("{} {:02X}h", d.id.class, d.class).trim().into(),
                ),
                (l.t("USB version", "Wersja USB"), bcd.unwrap_or_default()),
                (l.t("Link", "Łącze"), d.speed.label().into()),
                (
                    l.t("Best it can do", "Najwięcej potrafi"),
                    d.max_speed.label().into(),
                ),
                (l.t("Manufacturer", "Producent"), facts.manufacturer.clone()),
                (l.t("Product", "Produkt"), facts.product.clone()),
                (l.t("Serial number", "Numer seryjny"), facts.serial.clone()),
                (
                    l.t("Declared current", "Deklarowany prąd"),
                    facts
                        .power_ma
                        .map_or(String::new(), |ma| format!("{ma} mA")),
                ),
                (l.t("Service", "Usługa"), d.id.service.clone()),
                (l.t("Driver", "Sterownik"), d.id.driver.clone()),
                (
                    l.t("Problem code", "Kod problemu"),
                    if d.failed() {
                        format!("{} / {}", d.id.problem, d.status)
                    } else {
                        String::new()
                    },
                ),
            ];
            for (k, v) in rows.iter().filter(|r| !r.1.is_empty()) {
                y = row(&p, r, y, k, v, pal);
            }
            let hex = |b: &[u8]| {
                b.iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let mut copy = String::new();
            for (k, v) in [
                (l.t("Interfaces", "Interfejsy"), d.id.interfaces.join("\n")),
                (l.t("Instance", "Instancja"), d.id.instance.clone()),
                (l.t("Port", "Port"), port.key.clone()),
                (
                    l.t("Device descriptor", "Deskryptor urządzenia"),
                    hex(&d.descriptor),
                ),
                (l.t("Configuration", "Konfiguracja"), hex(&facts.config)),
            ] {
                if v.is_empty() {
                    continue;
                }
                y += 12.;
                text(&p, pos2(r.left(), y + 6.), k, 12., true, pal.sub);
                y += 17.;
                y += para(
                    &p,
                    pos2(r.left(), y),
                    &v,
                    11.5,
                    false,
                    r.width() - 6.,
                    pal.ink,
                );
                copy += &format!("{k}: {v}\n");
            }
            y += 26.;
            let name = l.t("Copy everything", "Kopiuj wszystko");
            if link(ui, "copy", pos2(r.left(), y), name, pal.brand).clicked() {
                for (k, v) in rows.iter().filter(|r| !r.1.is_empty()) {
                    copy += &format!("{k}: {v}\n");
                }
                ui.ctx().copy_text(format!("{}\n{copy}", d.id.name));
                self.say(l.t("Copied.", "Skopiowano."));
            }
            y + 24. - r.top()
        });
    }
    fn assistant(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let devices = self
            .snap
            .ports()
            .iter()
            .filter(|p| p.device.is_some())
            .count();
        let n = self.advice.len();
        let count = l.plural(
            devices,
            ["device", "devices"],
            ["urządzenie", "urządzenia", "urządzeń"],
        );
        let title = if n == 0 {
            l.t(
                "Everything runs at full speed",
                "Wszystko działa z pełną prędkością",
            )
            .to_owned()
        } else {
            l.plural(
                n,
                ["thing to improve", "things to improve"],
                ["rzecz do poprawy", "rzeczy do poprawy", "rzeczy do poprawy"],
            )
        };
        let advice = self.advice.clone();
        scroll(ui, "assistant", r, |ui, r| {
            let p = ui.painter().clone();
            let mut y = self.heading(&p, r, r.top(), &title, &count) + 18.;
            if n == 0 {
                let s = l.t(
                    "No device is held back by its port or cable, and no hub is short of power. Select something on the map to see details.",
                    "Żadnego urządzenia nie ogranicza port ani kabel, żadnemu hubowi nie brakuje prądu. Kliknij coś na mapie, żeby zobaczyć szczegóły.",
                );
                y += para(&p, pos2(r.left(), y), s, 13., false, r.width(), pal.sub);
            }
            for (i, a) in advice.iter().enumerate() {
                let Some(tip) = self.tip(a) else { continue };
                let top = y;
                // Reserve the hit area first so that the text lies above it.
                let slot = p.add(Shape::Noop);
                let w = r.width() - 26.;
                y += para(
                    &p,
                    pos2(r.left() + 14., y),
                    &tip.title,
                    14.,
                    true,
                    w,
                    pal.ink,
                ) + 2.;
                y += para(
                    &p,
                    pos2(r.left() + 14., y),
                    &tip.body,
                    13.,
                    false,
                    w,
                    pal.sub,
                );
                let area = Rect::from_min_max(pos2(r.left(), top), pos2(r.right() - 6., y));
                let res = hit(ui, ("advice", i), area, &tip.title);
                p.rect_filled(
                    rect(area.left(), top + 2., 3., area.height() - 4.),
                    1,
                    ORANGE,
                );
                if res.hovered() {
                    let bg = area.expand2(vec2(8., 6.));
                    p.set(slot, Shape::rect_filled(bg, 10, pal.hover));
                }
                if res.clicked() {
                    self.select(a.subject())
                }
                y += 20.;
            }
            y - r.top()
        });
    }
}
