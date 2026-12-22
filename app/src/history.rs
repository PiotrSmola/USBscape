//! Past tests and the connection log.
use crate::{theme::*, widgets::*, *};
use egui::*;
use usb_core::Speed;

/// Periods during which a device was connected, oldest first.
pub fn spans(log: &[storage::Event], device: &str, from: u64, now: u64) -> Vec<(u64, u64, Speed)> {
    let mut out: Vec<(u64, u64, Speed)> = vec![];
    let mut open: Option<(u64, Speed)> = None;
    let mut known = false;
    // The log is newest first.
    for e in log.iter().rev().filter(|e| e.device == device) {
        // The first entry also tells what the state was before it.
        if !known && e.change != Change::Connected {
            open = Some((0, e.speed))
        }
        known = true;
        if let Some((start, speed)) = open.take() {
            out.push((start, e.timestamp, speed))
        }
        if e.change != Change::Disconnected {
            open = Some((e.timestamp, e.speed))
        }
    }
    if let Some((start, speed)) = open {
        out.push((start, now, speed))
    }
    out.retain(|s| s.1 > from);
    for s in &mut out {
        s.0 = s.0.max(from)
    }
    out
}
impl App {
    pub fn history_view(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let side = ((r.width() - 1240.) * 0.5).max(24.);
        let area = Rect::from_min_max(pos2(side, 0.), pos2(r.right() - side, r.bottom()));
        let needle = self.search.trim().to_lowercase();
        scroll(ui, "history", area, |ui, r| {
            let p = ui.painter().clone();
            let mut y = r.top() + 119.;
            text(
                &p,
                pos2(r.left(), y),
                l.t("History", "Historia"),
                32.,
                true,
                pal.ink,
            );
            y += 38.;
            let items = [
                (false, l.t("Speed tests", "Testy prędkości")),
                (true, l.t("Connections", "Połączenia")),
            ];
            let mut tab = self.connections;
            words(ui, "history-tab", pos2(r.left(), y), &mut tab, &items, pal);
            self.connections = tab;
            y += 40.;
            y = if self.connections {
                self.connection_list(ui, r, y, &needle)
            } else {
                self.test_list(ui, r, y, &needle)
            };
            y + 40. - r.top()
        });
    }
    fn empty(&self, p: &Painter, r: Rect, y: f32, [title, body]: [&str; 2]) -> f32 {
        let pal = self.pal;
        text(p, pos2(r.left(), y + 20.), title, 17., true, pal.ink);
        let w = r.width().min(560.);
        y + 44. + para(p, pos2(r.left(), y + 38.), body, 13.5, false, w, pal.sub)
    }
    fn test_list(&mut self, ui: &mut Ui, r: Rect, mut y: f32, needle: &str) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let rows: Vec<Record> = self
            .history
            .iter()
            .filter(|t| {
                let s = format!("{} {} {}", t.name, self.place(&t.port), t.speed.label());
                needle.is_empty() || s.to_lowercase().contains(needle)
            })
            .cloned()
            .collect();
        if rows.is_empty() {
            let text = if self.history.is_empty() {
                [
                    l.t("No tests yet", "Nie ma jeszcze testów"),
                    l.t(
                        "Run a speed test on a drive. Results stay on this computer, so you can compare ports and drives later.",
                        "Uruchom test prędkości nośnika. Wyniki zostają na tym komputerze, więc później porównasz porty i nośniki.",
                    ),
                ]
            } else {
                [
                    l.t(
                        "Nothing matches the search",
                        "Nic nie pasuje do wyszukiwania",
                    ),
                    l.t(
                        "Try a drive or port name.",
                        "Spróbuj nazwy nośnika lub portu.",
                    ),
                ]
            };
            return self.empty(&p, r, y, text);
        }
        let of = |t: &Record, write| {
            t.result
                .metrics
                .iter()
                .find(|m| m.write == write)
                .map(|m| m.mbs)
        };
        let top = rows.iter().filter_map(|t| of(t, false)).fold(1., f64::max);
        let at = |k: f32| r.left() + r.width() * k;
        let cols = [0., 0.25, 0.42, 0.54, 0.66, 0.84];
        for (k, name) in cols.into_iter().zip([
            l.t("Drive", "Nośnik"),
            "Port",
            l.t("Link", "Łącze"),
            l.t("Test", "Test"),
            l.t("Read, MB/s", "Odczyt, MB/s"),
            l.t("Write, MB/s", "Zapis, MB/s"),
        ]) {
            text(&p, pos2(at(k), y), name, 12., true, pal.sub);
        }
        y += 14.;
        for (i, t) in rows.iter().enumerate() {
            let area = rect(r.left(), y, r.width() - 6., 56.);
            let res = hit(ui, ("test", i), area, &t.name);
            if res.hovered() {
                p.rect_filled(area.expand2(vec2(10., 0.)), 10, pal.hover);
            }
            p.hline(area.x_range(), y, Stroke::new(1.0_f32, pal.line));
            let c = area.center().y;
            let w = r.width();
            cropped(
                &p,
                pos2(at(0.), c - 8.),
                &t.name,
                14.,
                w * 0.23,
                true,
                pal.ink,
            );
            text(
                &p,
                pos2(at(0.), c + 11.),
                &l.when(t.timestamp),
                12.,
                false,
                pal.sub,
            );
            let place = self.place(&t.port);
            cropped(
                &p,
                pos2(at(cols[1]), c),
                &place,
                13.5,
                w * 0.15,
                false,
                pal.ink,
            );
            text(
                &p,
                pos2(at(cols[2]), c),
                t.speed.label(),
                13.5,
                true,
                pal.speed_text(t.speed),
            );
            let profile = l.profile(t.result.profile);
            cropped(
                &p,
                pos2(at(cols[3]), c),
                profile,
                13.5,
                w * 0.11,
                false,
                pal.sub,
            );
            for (k, write) in [(cols[4], false), (cols[5], true)] {
                let Some(v) = of(t, write) else { continue };
                text(&p, pos2(at(k), c - 7.), &l.rate(v), 15., true, pal.ink);
                let bar = rect(at(k), c + 8., w * 0.14, 5.);
                p.rect_filled(bar, 2, pal.line);
                let part = (bar.width() * (v / top) as f32).clamp(4., bar.width());
                let fill = Rect::from_min_size(bar.min, vec2(part, 5.));
                p.rect_filled(fill, 2, pal.speed(t.speed));
            }
            if res.clicked() && self.bench.active.is_none() {
                let volume = self
                    .snap
                    .volumes()
                    .into_iter()
                    .find(|v| v.1.key() == t.device);
                if let Some((_, _, v)) = volume {
                    self.bench.target = v.guid.clone()
                }
                self.bench.result = Some(t.clone());
                self.bench.error = None;
                self.bench.cables = false;
                self.page = Page::Bench;
            }
            y += 56.;
        }
        y
    }
    fn connection_list(&mut self, ui: &mut Ui, r: Rect, mut y: f32, needle: &str) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let log: Vec<_> = self
            .log
            .iter()
            .filter(|e| {
                let s = format!("{} {}", e.name, self.place(&e.port));
                needle.is_empty() || s.to_lowercase().contains(needle)
            })
            .cloned()
            .collect();
        if log.is_empty() {
            return self.empty(
                &p,
                r,
                y,
                [
                    l.t("No changes recorded", "Brak zapisanych zmian"),
                    l.t(
                        "Every time a device connects, disconnects or changes speed, it appears here. Useful for finding a loose socket or a failing cable.",
                        "Każde wpięcie, rozłączenie i zmiana prędkości pojawi się tutaj. Pomaga znaleźć luźne gniazdo lub psujący się kabel.",
                    ),
                ],
            );
        }
        let now = storage::now();
        let mut devices: Vec<(&str, &str)> = vec![];
        for e in &log {
            if !devices.iter().any(|d| d.0 == e.device) {
                devices.push((&e.device, &e.name))
            }
        }
        for (key, name) in &devices {
            if let Some(n) = self.dropouts(key) {
                let times = l.plural(n, ["time", "times"], ["raz", "razy", "razy"]);
                let (title, body) = if l.0 {
                    (
                        format!("{name} rozłączył się {times} w ciągu godziny"),
                        "Najpierw zmień kabel, potem port. Jeśli to dysk bez zasilacza, spróbuj portu w komputerze zamiast huba.",
                    )
                } else {
                    (
                        format!("{name} disconnected {times} within an hour"),
                        "Change the cable first, then the port. A drive without its own power may need a port on the computer instead of a hub.",
                    )
                };
                let top = y;
                y += para(
                    &p,
                    pos2(r.left() + 16., y),
                    &title,
                    15.,
                    true,
                    r.width() - 20.,
                    pal.ink,
                ) + 2.;
                y += para(
                    &p,
                    pos2(r.left() + 16., y),
                    body,
                    13.,
                    false,
                    r.width() - 20.,
                    pal.sub,
                );
                p.rect_filled(rect(r.left(), top, 3., y - top), 1, ORANGE);
                y += 24.;
            }
        }
        // One lane per device: a bar while it was connected, a gap when not.
        let hour = 3_600_000;
        let oldest = log.last().map_or(now, |e| e.timestamp);
        let hours = (now.saturating_sub(oldest) / hour + 1).clamp(1, 24);
        let from = now - hours * hour;
        let lane = Rect::from_min_max(
            pos2(r.left() + 230., y + 12.),
            pos2(r.right() - 8., y + 12. + devices.len().min(6) as f32 * 30.),
        );
        let x =
            |t: u64| lane.left() + lane.width() * (t.max(from) - from) as f32 / (now - from) as f32;
        for i in 0..=4 {
            let t = from + (now - from) * i / 4;
            let s = if i == 4 {
                l.t("now", "teraz").into()
            } else {
                l.when(t)
            };
            let s = s.rsplit(' ').next().unwrap_or_default().to_owned();
            p.vline(x(t), lane.y_range(), Stroke::new(1.0_f32, pal.line));
            centered(
                &p,
                pos2(x(t).min(lane.right() - 14.), y),
                &s,
                11.5,
                false,
                pal.sub,
            );
        }
        for (i, (key, name)) in devices.iter().take(6).enumerate() {
            let c = lane.top() + 15. + i as f32 * 30.;
            cropped(&p, pos2(r.left(), c), name, 13.5, 210., true, pal.ink);
            for (a, b, speed) in spans(&log, key, from, now) {
                let bar = Rect::from_min_max(pos2(x(a), c - 4.), pos2(x(b).max(x(a) + 2.), c + 4.));
                p.rect_filled(bar, 2, pal.speed(speed));
            }
        }
        y = lane.bottom() + 34.;
        let at = |k: f32| r.left() + r.width() * k;
        for (i, e) in log.iter().take(300).enumerate() {
            let row = rect(r.left(), y, r.width() - 6., 36.);
            if !ui.is_rect_visible(row) {
                y += 36.;
                continue;
            }
            if i > 0 {
                p.hline(row.x_range(), y, Stroke::new(1.0_f32, pal.line));
            }
            let c = row.center().y;
            let (word, ink) = match e.change {
                Change::Connected => (l.t("connected", "wpięty"), pal.good),
                Change::Disconnected => (l.t("disconnected", "rozłączony"), pal.warn),
                Change::Changed => (l.t("link changed", "zmiana łącza"), pal.brand),
            };
            text(
                &p,
                pos2(at(0.), c),
                &l.when(e.timestamp),
                13.,
                false,
                pal.sub,
            );
            text(&p, pos2(at(0.16), c), word, 13., true, ink);
            cropped(
                &p,
                pos2(at(0.3), c),
                &e.name,
                13.5,
                r.width() * 0.32,
                true,
                pal.ink,
            );
            let place = self.place(&e.port);
            cropped(
                &p,
                pos2(at(0.65), c),
                &place,
                13.,
                r.width() * 0.2,
                false,
                pal.sub,
            );
            let s = if e.failed {
                l.t("failed", "błąd")
            } else {
                e.speed.label()
            };
            right(
                &p,
                pos2(row.right(), c),
                s,
                13.,
                true,
                if e.failed {
                    pal.warn
                } else {
                    pal.speed_text(e.speed)
                },
            );
            y += 36.;
        }
        y
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connected_periods() {
        let e = |timestamp, change| storage::Event {
            timestamp,
            change,
            device: "a".into(),
            speed: Speed::High,
            ..Default::default()
        };
        let log = [e(80, Change::Connected), e(50, Change::Disconnected)];
        let times = |from| {
            spans(&log, "a", from, 100)
                .iter()
                .map(|s| (s.0, s.1))
                .collect::<Vec<_>>()
        };
        assert_eq!(times(10), [(10, 50), (80, 100)]);
        assert_eq!(times(60), [(80, 100)]);
        assert!(spans(&log, "b", 0, 100).is_empty());
    }
}
