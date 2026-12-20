use super::*;
use egui::{emath::TSTransform, epaint::CubicBezierShape, *};
use paint::*;
use usb_core::{Device, Hub, Port, Speed};

// Numbers are local to a hub. A bare "Port 3" on a child hub would be
// indistinguishable from the port that is already in use on its parent.
pub(super) fn faster_port<'a>(current: &Port, ports: &[&'a Port]) -> Option<&'a Port> {
    ports.iter().copied().find(|p| {
        p.hub_path == current.hub_path
            && p.number != current.number
            && p.usb3
            && !p.internal
            && p.device.is_none()
            && p.error.is_none()
    })
}

struct Row<'a> {
    port: &'a Port,
    pos: Pos2,
    dot: bool,
}
struct Bus<'a> {
    hub: &'a Hub,
    top: Pos2,
    bottom: f32,
    depth: usize,
    link: Option<Pos2>,
}
#[derive(Default)]
struct Layout<'a> {
    rows: Vec<Row<'a>>,
    buses: Vec<Bus<'a>>,
    size: Vec2,
}
impl<'a> Layout<'a> {
    fn tree(s: &'a Snapshot, m: &MapState, expert: bool) -> Self {
        let mut layout = Self::default();
        let mut y = 60.;
        for h in &s.roots {
            y = layout.hub(h, m, expert, 0, y, None) + 96.;
        }
        layout.size.y = (y - 80.).max(60.);
        layout
    }
    fn hub(
        &mut self,
        h: &'a Hub,
        m: &MapState,
        expert: bool,
        depth: usize,
        start: f32,
        link: Option<Pos2>,
    ) -> f32 {
        let x = 22. + depth as f32 * 490.;
        let mut y = start;
        let mut dots = 0;
        for p in &h.ports {
            if (p.internal && !m.internal && !expert && !p.contains_disk())
                || (p.device.is_none() && p.error.is_none() && m.empty_hidden)
                || (m.disks && !p.contains_disk())
            {
                continue;
            }
            let dot = p.device.is_none() && p.error.is_none() && !expert;
            if !dot && dots > 0 {
                y += 48.;
                dots = 0
            }
            let pos = pos2(x + if dot { (dots % 10) as f32 * 33. } else { 0. }, y);
            self.rows.push(Row { port: p, pos, dot });
            if dot {
                dots += 1;
                if dots % 10 == 0 {
                    y += 36.
                }
                continue;
            }
            if let Some(sub) = p.device.as_ref().and_then(|d| d.hub.as_ref())
                && !m.folded.contains(&p.key)
            {
                let end = self.hub(sub, m, expert, depth + 1, y, Some(pos + vec2(452., 0.)));
                y = y.max(end - 66.);
            }
            y += 66.;
        }
        if dots > 0 {
            y += 58.
        }
        let bottom = (y - 42.).max(start + 20.);
        self.buses.push(Bus {
            hub: h,
            top: pos2(x, start),
            bottom,
            depth,
            link,
        });
        self.size.x = self.size.x.max(x + 470.);
        y.max(start + 40.)
    }
}
pub fn lens(ui: &Ui, clip: Rect) {
    let Some(c) = ui.ctx().pointer_hover_pos().filter(|v| clip.contains(*v)) else {
        return;
    };
    let radius = 73.;
    let r = Rect::from_center_size(c, Vec2::splat(2. * radius));
    let p = ui.painter().with_clip_rect(clip);
    let shapes = ui.ctx().graphics(|g| {
        g.get(p.layer_id())
            .map(|l| {
                l.all_entries()
                    .filter(|s| {
                        s.clip_rect.contains(c)
                            && s.shape.visual_bounding_rect().intersects(r.shrink(34.))
                            && !matches!(s.shape, Shape::Callback(_))
                    })
                    .map(|s| s.shape.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
    p.circle_filled(c, radius + 4., Color32::from_black_alpha(30));
    let scale = TSTransform::from_translation(-c.to_vec2()) * TSTransform::from_scaling(2.);
    let transform = TSTransform::from_translation(c.to_vec2() * 2.) * scale;
    let shapes: Vec<_> = shapes
        .into_iter()
        .map(|mut s| {
            s.transform(transform);
            s
        })
        .collect();
    for index in 0..32 {
        let y = radius * (index as f32 / 16. - 1.);
        let w = (radius * radius - (y + radius / 32.).powi(2))
            .max(0.)
            .sqrt();
        let strip = p.with_clip_rect(rect(c.x - w, c.y + y, 2. * w, radius / 16. + 0.5));
        for s in &shapes {
            if s.visual_bounding_rect().intersects(strip.clip_rect()) {
                strip.add(s.clone());
            }
        }
    }
    p.circle_stroke(c, radius, Stroke::new(3.0_f32, Color32::WHITE));
    p.circle_stroke(
        c,
        radius - 3.,
        Stroke::new(2.0_f32, Color32::from_white_alpha(110)),
    );
    p.circle_filled(c + vec2(55., 56.), 16., Color32::WHITE);
    text(&p, c + vec2(45., 56.), "2×", 13., true, Color32::BLACK);
}
impl App {
    pub fn port_name(&self, p: &Port) -> String {
        let mut label = format!("Port {}", p.number);
        if p.type_c {
            label.push_str(" · USB-C")
        }
        if let Some(l) = self.labels.get(&p.key).filter(|l| !l.name.is_empty()) {
            label.push_str(" · ");
            label.push_str(&l.name)
        }
        label
    }
    pub fn diagnosis(&self, d: &Device) -> &'static str {
        if d.failed() {
            self.lang.t(
                "The system reported a device error.",
                "System zgłosił błąd urządzenia.",
            )
        } else if d.limited() {
            self.lang.t(
                "The link is limiting this device. Try another port or cable.",
                "Łącze ogranicza urządzenie. Spróbuj innego portu lub kabla.",
            )
        } else if d.speed == Speed::Unknown {
            self.lang.t(
                "Connection speed is unavailable.",
                "Prędkość łącza jest nieznana.",
            )
        } else {
            self.lang.t(
                "No link speed issue detected.",
                "Nie wykryto ograniczenia łącza.",
            )
        }
    }
    pub fn map_view(&mut self, ui: &mut Ui, area: Rect) {
        let l = self.lang;
        let pal = self.pal;
        let snap = self.snap.clone();
        let card = !self.select.is_empty() && snap.find(&self.select).is_some();
        let mut canvas = area;
        if card {
            canvas.max.x -= 340.;
        }
        canvas.max.y -= 51.;
        let ports = snap.ports();
        let problem = ports
            .iter()
            .filter_map(|p| Some((*p, p.device.as_ref()?)))
            .filter(|(_, d)| d.failed() || d.limited())
            .max_by_key(|(_, d)| d.failed());
        if let Some((port, dev)) = problem {
            let (action, info) = if !dev.failed()
                && dev.speed < Speed::Super
                && let Some(other) = faster_port(port, &ports)
            {
                (
                    other.key.as_str(),
                    format!(
                        "{} · {} → {} ({})",
                        dev.id.name,
                        dev.speed.label(),
                        l.t("Try a faster port", "Wypróbuj szybszy port"),
                        self.port_name(other)
                    ),
                )
            } else {
                (
                    port.key.as_str(),
                    format!("{} · {}", dev.id.name, self.diagnosis(dev)),
                )
            };
            let bar = rect(
                canvas.left() + 14.,
                canvas.top() + 6.,
                canvas.width() - 36.,
                33.,
            );
            let response = hit(ui, "diagnosis", bar, &info).on_hover_text(&info);
            let painter = ui.painter();
            painter.rect_filled(rect(bar.left(), bar.top() + 3., 3., 27.), 2, ORANGE);
            cropped(
                painter,
                bar.left_center() + vec2(13., 0.),
                &info,
                13.,
                bar.width() - 20.,
                true,
                pal.warn,
            );
            if response.clicked() {
                self.select(action);
                self.map.empty_hidden = false;
                self.map.disks = false;
                self.map.fit = true;
            }
            canvas.min.y += 45.;
        }
        let p = ui.painter().with_clip_rect(canvas);
        let ctrl_y = area.bottom() - 34.;
        let x = area.left() + 8.;
        if button(
            ui,
            "filter",
            rect(x, ctrl_y - 15., 78., 30.),
            l.t("Filters", "Filtry"),
            false,
            self.map.empty_hidden || self.map.disks || self.map.internal,
        )
        .clicked()
        {
            self.map.fit = true;
            ui.ctx().data_mut(|d| {
                let id = Id::new("filter-open");
                let v = d.get_temp::<bool>(id).unwrap_or_default();
                d.insert_temp(id, !v)
            });
        }
        for (i, (caption, id)) in [("−", "minus"), ("+", "plus"), ("↔", "fit"), ("2×", "lens")]
            .into_iter()
            .enumerate()
        {
            let b = button(
                ui,
                id,
                rect(x + 84. + i as f32 * 36., ctrl_y - 15., 34., 30.),
                caption,
                false,
                id == "lens" && self.map.lens,
            );
            if b.on_hover_text(match id {
                "fit" => l.t("Fit map", "Dopasuj"),
                "lens" => l.t("Magnifier", "Lupa"),
                _ => "Zoom",
            })
            .clicked()
            {
                match id {
                    "minus" => self.map.zoom = (self.map.zoom / 1.15).max(0.23),
                    "plus" => self.map.zoom = (self.map.zoom * 1.15).min(3.),
                    "fit" => self.map.fit = true,
                    _ => self.map.lens = !self.map.lens,
                }
            }
        }
        if button(
            ui,
            "refresh",
            rect(x + 230., ctrl_y - 15., 85., 30.),
            l.t("Refresh", "Odśwież"),
            false,
            false,
        )
        .clicked()
        {
            let _ = self.req.send(Request::Refresh);
        }
        let mut bx = x + 338.;
        for (s, name) in [
            (Speed::Full, "12M"),
            (Speed::High, "480M"),
            (Speed::Super, "5G"),
            (Speed::Plus, "10G"),
            (Speed::Dual, "20G"),
            (Speed::Unknown, l.t("Limited", "Ograniczone")),
        ] {
            if bx + 70. > canvas.right() {
                break;
            }
            ui.painter().line_segment(
                [pos2(bx, ctrl_y), pos2(bx + 17., ctrl_y)],
                Stroke::new(
                    2.5_f32,
                    if s == Speed::Unknown {
                        ORANGE
                    } else {
                        color(s)
                    },
                ),
            );
            text(
                ui.painter(),
                pos2(bx + 22., ctrl_y),
                name,
                12.,
                false,
                pal.sub,
            );
            bx += 68.;
        }
        if ui.ctx().data(|d| {
            d.get_temp::<bool>(Id::new("filter-open"))
                .unwrap_or_default()
        }) {
            egui::Area::new(Id::new("filters"))
                .fixed_pos(pos2(x, ctrl_y - 168.))
                .order(Order::Foreground)
                .show(ui.ctx(), |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.checkbox(
                            &mut self.map.empty_hidden,
                            l.t("Hide free ports", "Ukryj wolne porty"),
                        );
                        ui.add_enabled(
                            !self.settings.expert,
                            Checkbox::new(
                                &mut self.map.internal,
                                l.t("Show internal devices", "Pokaż urządzenia wewnętrzne"),
                            ),
                        );
                        ui.checkbox(&mut self.map.disks, l.t("Storage only", "Tylko nośniki"));
                        if ui.button(l.t("Done", "Gotowe")).clicked() {
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(Id::new("filter-open"), false));
                            self.map.fit = true;
                        }
                    });
                });
        }
        if snap.roots.is_empty() {
            let msg = if snap.generation == 0 {
                l.t("Scanning USB…", "Wykrywanie USB…")
            } else if !snap.warnings.is_empty() {
                l.t(
                    "USB access is unavailable in this environment. Try --demo.",
                    "Brak dostępu do USB w tym środowisku. Wypróbuj --demo.",
                )
            } else {
                l.t(
                    "No USB controllers found. Check device access and refresh.",
                    "Brak kontrolerów USB. Sprawdź dostęp i odśwież mapę.",
                )
            };
            p.text(
                canvas.center(),
                Align2::CENTER_CENTER,
                msg,
                font(17., true),
                pal.sub,
            );
            return;
        }
        let bg = ui.interact(canvas, Id::new("pan"), Sense::click_and_drag());
        if bg.dragged() {
            self.map.pan += bg.drag_delta()
        }
        if bg.double_clicked() {
            self.map.fit = true
        }
        let graph = Layout::tree(&snap, &self.map, self.settings.expert);
        if self.map.fit {
            self.map.zoom = ((canvas.width() - 50.) / graph.size.x)
                .min((canvas.height() - 40.) / graph.size.y)
                .clamp(0.35, 1.1);
            self.map.pan = vec2(20., 18.);
            self.map.fit = false;
        }
        if let Some(mouse) = ui.ctx().pointer_hover_pos().filter(|v| canvas.contains(*v)) {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            let z = self.map.zoom;
            self.map.zoom = (z * (delta * 0.003).exp()).clamp(0.23, 3.);
            let center = mouse - canvas.min;
            self.map.pan = center - (center - self.map.pan) * (self.map.zoom / z);
        }
        let z = self.map.zoom;
        let at = |v: Pos2| canvas.min + self.map.pan + v.to_vec2() * z;
        let origin = at(Pos2::ZERO);
        let at = |v: Pos2| origin + v.to_vec2() * z;
        for bus in &graph.buses {
            let a = at(bus.top);
            let end = at(pos2(bus.top.x, bus.bottom));
            if let Some(link) = bus.link {
                let b = at(link);
                p.add(CubicBezierShape::from_points_stroke(
                    [b, b + vec2(18. * z, 0.), a - vec2(18. * z, 0.), a],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(2. * z, color(Speed::Super)),
                ));
            }
            p.line_segment([a - vec2(0., 14. * z), end], Stroke::new(7. * z, pal.ink));
            let h = bus.hub;
            let name = if h.name.is_empty() {
                "USB Hub"
            } else {
                &h.name
            };
            cropped(
                &p,
                a - vec2(8., 51.) * z,
                name,
                15. * z,
                450. * z,
                true,
                pal.ink,
            );
            let power: u32 = h
                .ports
                .iter()
                .filter_map(|port| self.details.get(&port.key)?.power_ma.map(u32::from))
                .sum();
            let budget = h.budget();
            let mut s = format!(
                "{} · {} {}",
                if bus.depth == 0 {
                    l.t("Root hub", "Główny hub")
                } else {
                    "Hub"
                },
                h.ports.len(),
                l.t("ports", "portów")
            );
            if power != 0 {
                let complete = h.ports.iter().filter(|p| p.device.is_some()).all(|p| {
                    self.details
                        .get(&p.key)
                        .is_some_and(|v| v.power_ma.is_some())
                });
                let prefix = if complete { "" } else { "≥" };
                s += &format!(" · {prefix}{power}/{budget} mA");
                let bar = Rect::from_min_size(a + vec2(245., -35.) * z, vec2(115., 6.) * z);
                p.rect_filled(bar, 3, pal.line);
                let fraction = (power as f32 / budget.max(1) as f32).min(1.);
                p.rect_filled(
                    Rect::from_min_size(bar.min, vec2(bar.width() * fraction, bar.height())),
                    3,
                    if power > budget { ORANGE } else { GREEN },
                );
            }
            if let Some(code) = h.error {
                s += l.t(" · Limited data", " · Ograniczone dane");
                if self.settings.expert {
                    s += &format!(" ({code})")
                }
            }
            text(
                &p,
                a - vec2(8., 31.) * z,
                &s,
                12. * z,
                false,
                if power > budget || h.error.is_some() {
                    pal.warn
                } else {
                    pal.sub
                },
            );
        }
        let old = self.map.old.clone();
        let elapsed = old
            .as_ref()
            .map(|(_, t)| t.elapsed().as_secs_f32())
            .unwrap_or(1.);
        if elapsed < 0.36 {
            ui.ctx().request_repaint()
        } else {
            self.map.old = None
        }
        let prev = old
            .as_ref()
            .map(|(s, _)| Layout::tree(s, &self.map, self.settings.expert));
        if let Some(g) = &prev
            && elapsed < 0.25
        {
            for r in &g.rows {
                if let Some(d) = &r.port.device
                    && snap
                        .find(&r.port.key)
                        .and_then(|p| p.device.as_ref())
                        .is_none()
                {
                    let mut ghost = p.clone();
                    ghost.set_opacity(1. - elapsed * 4.);
                    let rect = Rect::from_min_size(
                        at(r.pos) + vec2(210. - elapsed * 580., -23.) * z,
                        vec2(234., 46.) * z,
                    );
                    ghost.rect_filled(rect, 12, pal.card);
                    cropped(
                        &ghost,
                        rect.left_center() + vec2(12., 0.),
                        &d.id.name,
                        13. * z,
                        208. * z,
                        true,
                        pal.ink,
                    );
                }
            }
        }
        let mut picked = None;
        for row in &graph.rows {
            let port = row.port;
            let d = port.device.as_ref();
            let prev = prev
                .as_ref()
                .and_then(|g| g.rows.iter().find(|r| r.port.key == port.key));
            let t = (elapsed / 0.35).min(1.);
            let a = at(prev
                .map(|r| r.pos.lerp(row.pos, t * t * (3. - 2. * t)))
                .unwrap_or(row.pos));
            let added = prev.is_none_or(|r| r.port.device.is_none()) && d.is_some() && t < 1.;
            let mut pn = p.clone();
            let name = self.port_name(port);
            let selected = self.select == port.key;
            let info = d
                .map(|d| {
                    format!(
                        "{} {} {} {} {:?}",
                        d.id.name,
                        d.hardware_id(),
                        d.id.service,
                        d.id.class,
                        d.id.interfaces
                    )
                })
                .unwrap_or_default();
            let search = format!("{name} {info} {}", port.key).to_lowercase();
            let matched = self.search.is_empty() || search.contains(&self.search.to_lowercase());
            if !matched {
                pn.set_opacity(0.25);
            }
            let c = match d {
                Some(d) if d.limited() || d.failed() => ORANGE,
                Some(d) => color(d.speed),
                None if port.error.is_some() => ORANGE,
                None if port.usb3 => color(Speed::Super),
                None => pal.sub,
            };
            let socket_center = a + vec2(36., 0.) * z;
            let slide = if added {
                (1. - t).powi(3) * (t * 7.).cos() * 130.
            } else {
                0.
            };
            let card = Rect::from_min_size(a + vec2(211. - slide, -24.) * z, vec2(241., 48.) * z);
            let mut rr = if row.dot {
                Rect::from_center_size(socket_center, Vec2::splat(27. * z))
            } else {
                Rect::from_min_max(a + vec2(6., -24.) * z, card.max)
            };
            rr = rr.intersect(canvas);
            if !rr.is_positive() {
                continue;
            }
            let desc = format!("{name} {info}");
            let res = hit(ui, ("node", &port.key), rr, &desc).on_hover_text(&desc);
            if row.dot {
                pn.circle(
                    socket_center,
                    7. * z,
                    if selected || res.hovered() {
                        c
                    } else {
                        pal.card
                    },
                    Stroke::new(2. * z, c),
                );
            } else {
                let thickness = if d.is_some_and(|d| d.speed >= Speed::Super) {
                    3.
                } else {
                    1.7
                };
                let b = if d.is_some() {
                    card.left_center()
                } else {
                    socket_center
                };
                pn.line_segment([a, b], Stroke::new(thickness * z, c));
                socket(
                    &pn,
                    Rect::from_center_size(socket_center, vec2(35., 17.) * z),
                    c,
                    port.type_c,
                );
                let title = if port.error.is_some() {
                    format!("{name} · {}", l.t("Unavailable", "Brak dostępu"))
                } else if d.is_none() {
                    format!("{name} · {}", l.t("Free", "Wolny"))
                } else {
                    name.clone()
                };
                cropped(
                    &pn,
                    a + vec2(64., -12.) * z,
                    &title,
                    12. * z,
                    144. * z,
                    false,
                    if selected || port.error.is_some() {
                        c
                    } else {
                        pal.sub
                    },
                );
                if let Some(dev) = d {
                    shadow(&pn, card, 12, false);
                    let border = if selected {
                        pal.ink
                    } else if res.hovered() || !self.search.is_empty() && matched {
                        BLUE
                    } else if dev.limited() || dev.failed() {
                        ORANGE
                    } else {
                        pal.line
                    };
                    pn.rect(
                        card,
                        12,
                        pal.card,
                        Stroke::new(if selected { 2_f32 } else { 1.3_f32 }, border),
                        StrokeKind::Inside,
                    );
                    let badge = Rect::from_center_size(
                        card.left_center() + vec2(24. * z, 0.),
                        Vec2::splat(27. * z),
                    );
                    pn.rect_filled(badge, 7, c.gamma_multiply(0.13));
                    socket(
                        &pn,
                        Rect::from_center_size(badge.center(), vec2(17., 10.) * z),
                        c,
                        port.type_c,
                    );
                    let drives = dev
                        .id
                        .volumes
                        .iter()
                        .map(|v| v.drive.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let plus = if dev.hub.is_some() {
                        if self.map.folded.contains(&port.key) {
                            "[+] "
                        } else {
                            "[−] "
                        }
                    } else {
                        ""
                    };
                    let name = format!("{plus}{}  {drives}", dev.id.name);
                    cropped(
                        &pn,
                        card.left_center() + vec2(44., -8.) * z,
                        &name,
                        13.4 * z,
                        190. * z,
                        true,
                        pal.ink,
                    );
                    let mut subtitle = dev.speed.label().to_string();
                    if dev.limited() {
                        subtitle += &format!("  →  {}", dev.max_speed.label());
                    }
                    if self.settings.expert {
                        subtitle += &format!(" · {}", dev.hardware_id());
                    }
                    if dev.failed() {
                        subtitle += &format!(" · ! {}", dev.id.problem);
                    }
                    cropped(
                        &pn,
                        card.left_center() + vec2(44., 9.) * z,
                        &subtitle,
                        11.8 * z,
                        191. * z,
                        false,
                        if dev.limited() || dev.failed() {
                            pal.warn
                        } else {
                            pal.sub
                        },
                    );
                }
            }
            if res.clicked() {
                if d.is_some_and(|v| v.hub.is_some())
                    && (res
                        .interact_pointer_pos()
                        .is_some_and(|p| p.x < card.left() + 68. * z)
                        || selected)
                    && !self.map.folded.remove(&port.key)
                {
                    self.map.folded.insert(port.key.clone());
                }
                picked = Some(port.key.clone());
            }
            res.context_menu(|ui| {
                if let Some(dev) = d {
                    if !dev.id.volumes.is_empty()
                        && ui.button(l.t("Speed test", "Test prędkości")).clicked()
                    {
                        self.open_test(ui.ctx(), &port.key);
                        ui.close()
                    }
                    if ui.button(l.t("Copy VID:PID", "Kopiuj VID:PID")).clicked() {
                        ui.ctx().copy_text(dev.hardware_id());
                        ui.close()
                    }
                    if self.can_eject(dev)
                        && ui
                            .button(l.t("Safely eject", "Wysuń bezpiecznie"))
                            .clicked()
                    {
                        self.eject(dev);
                        ui.close()
                    }
                }
                if ui
                    .button(l.t("Edit port label", "Zmień etykietę"))
                    .clicked()
                {
                    picked = Some(port.key.clone());
                    ui.close()
                }
                if ui
                    .button(l.t("System devices", "Urządzenia systemowe"))
                    .clicked()
                {
                    platform::manager();
                    ui.close()
                }
            });
        }
        if self.map.lens {
            lens(ui, canvas)
        }
        if let Some(k) = picked {
            self.select(&k);
        }
        if let Some(port) = snap.find(&self.select) {
            let card = rect(
                area.right() - 343.,
                area.top() + 4.,
                332.,
                area.height() - 22.,
            );
            self.glass(ui.painter(), card, 28, false);
            self.inspector(ui, card.shrink2(vec2(23., 23.)), port, false);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_hubs_reserve_space_and_fold() {
        let mut child = Hub::default();
        for n in 0..5 {
            child.ports.push(Port {
                number: n,
                ..Default::default()
            })
        }
        let hub = Port {
            key: "hub".into(),
            device: Some(Device {
                hub: Some(child),
                ..Default::default()
            }),
            ..Default::default()
        };
        let root = Hub {
            ports: vec![hub, Port::default()],
            ..Default::default()
        };
        let snap = Snapshot {
            roots: vec![root],
            ..Default::default()
        };
        let mut m = MapState::default();
        let tree = Layout::tree(&snap, &m, true);
        assert_eq!(tree.rows.len(), 7);
        assert!(tree.rows[6].pos.y > tree.rows[5].pos.y);
        m.folded.insert("hub".into());
        assert_eq!(Layout::tree(&snap, &m, true).rows.len(), 2);
    }
}
