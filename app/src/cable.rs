//! Compare cables: the same device in the same port, one cable after another.
use crate::{theme::*, widgets::*, window::TOP, *};
use egui::*;
use usb_core::Speed;

#[derive(Default)]
pub struct State {
    pub name: String,
    /// The running test belongs to a cable.
    pub running: bool,
    /// The compared device. It is unplugged while the user swaps cables.
    device: String,
}
#[derive(Debug, PartialEq)]
pub enum Finding {
    /// The link reached everything the device can do.
    Full,
    /// Another cable in the same port was faster, so this one is to blame.
    Slow,
    /// Below the device's best, with nothing to compare against yet.
    Suspect,
    Unknown,
}
pub fn judge(c: &Cable, all: &[&Cable]) -> Finding {
    let better = all
        .iter()
        .any(|o| o.device == c.device && o.port == c.port && o.speed > c.speed);
    match c.speed {
        Speed::Unknown => Finding::Unknown,
        _ if better => Finding::Slow,
        s if s < c.max_speed => Finding::Suspect,
        _ => Finding::Full,
    }
}
/// Two results from one port with the same link speed.
fn same_link(all: &[&Cable]) -> bool {
    all.iter().enumerate().any(|(i, a)| {
        all[i + 1..]
            .iter()
            .any(|b| a.port == b.port && a.speed == b.speed)
    })
}
impl App {
    fn cable_target(&self) -> Option<(String, String)> {
        let v = self
            .snap
            .volumes()
            .into_iter()
            .find(|v| v.2.guid == self.bench.target);
        v.map(|(_, d, _)| (d.key(), d.id.name.clone()))
    }
    /// A name such as "Cable B" when the user gives none.
    fn cable_name(&self, device: &str) -> String {
        let typed = self.cable.name.trim();
        if !typed.is_empty() {
            return typed.into();
        }
        let used: Vec<_> = self
            .cables
            .iter()
            .filter(|c| c.device == device)
            .map(|c| c.label.as_str())
            .collect();
        ('A'..='Z')
            .map(|c| format!("{} {c}", self.lang.t("Cable", "Kabel")))
            .find(|n| !used.contains(&n.as_str()))
            .unwrap_or_else(|| self.lang.t("Cable", "Kabel").into())
    }
    pub fn cable_measured(&mut self, t: &Record) {
        if !std::mem::take(&mut self.cable.running) {
            return;
        }
        let of = |write| {
            t.result
                .metrics
                .iter()
                .find(|m| m.write == write)
                .map(|m| m.mbs)
        };
        let device = self.snap.find(&t.port).and_then(|p| p.device.as_ref());
        let c = Cable {
            timestamp: t.timestamp,
            label: self.cable_name(&t.device),
            device: t.device.clone(),
            name: t.name.clone(),
            port: t.port.clone(),
            speed: t.speed,
            max_speed: device.map(|d| d.max_speed).unwrap_or(t.speed),
            read: of(false),
            write: of(true),
        };
        if let Some(db) = &self.store
            && let Err(e) = db.add_cable(&c)
        {
            self.trouble(e)
        }
        self.cables.insert(0, c);
        self.cable.name.clear();
    }
    /// The drive came back, presumably on another cable.
    pub fn cable_scan<'a>(&mut self, keys: impl Iterator<Item = &'a String>) {
        if self.bench.mode != Mode::Cable || self.surface != Some(Surface::Window) {
            return;
        }
        let snap = self.snap.clone();
        for d in keys.filter_map(|k| snap.find(k)?.device.as_ref()) {
            let known = self.cables.iter().any(|c| c.device == d.key());
            if let Some(v) = d.id.volumes.first().filter(|_| known) {
                self.bench.target = v.guid.clone();
                let (name, speed) = (&d.id.name, d.speed.label());
                self.say(match self.lang.0 {
                    true => format!("{name} ma teraz łącze {speed}. Możesz mierzyć."),
                    false => format!("{name} now has a {speed} link. Ready to measure."),
                });
            }
        }
    }
    pub fn cable_options(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let p = ui.painter().clone();
        let title = l.t("Cable name", "Nazwa kabla");
        text(&p, pos2(r.left(), y), title, 12., true, pal.sub);
        let hint = self
            .cable_target()
            .map(|t| self.cable_name(&t.0))
            .unwrap_or_default();
        let area = rect(r.left(), y + 11., r.width() - 6., 30.);
        field(ui, "cable-name", area, &mut self.cable.name, &hint, pal);
        y += 66.;
        for (i, s) in [
            l.t(
                "Measure the cable that is plugged in.",
                "Zmierz kabel, który jest podłączony.",
            ),
            l.t(
                "Swap the cable. Keep the same port, or the result means nothing.",
                "Zmień kabel. Zostaw ten sam port, inaczej wynik nic nie powie.",
            ),
            l.t("Measure again and compare.", "Zmierz ponownie i porównaj."),
        ]
        .iter()
        .enumerate()
        {
            text(
                &p,
                pos2(r.left(), y + 10.),
                &format!("{}.", i + 1),
                13.5,
                true,
                pal.ink,
            );
            y += para(
                &p,
                pos2(r.left() + 22., y),
                s,
                13.5,
                false,
                r.width() - 30.,
                pal.sub,
            ) + 8.;
        }
        y + 10.
    }
    pub fn cable_view(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        if let Some((device, _)) = self.cable_target() {
            self.cable.device = device
        }
        let device = self.cable.device.clone();
        let tall = r.height();
        scroll(ui, "cables", r, |ui, r| {
            let p = ui.painter().clone();
            let mut y = self.bench_error(&p, r, r.top() + TOP + 8.);
            if let Some((t, _)) = &self.bench.active {
                return self.bench_running(&p, r, y, tall, t.record.clone()) - r.top();
            }
            let all: Vec<Cable> = self
                .cables
                .iter()
                .filter(|c| c.device == device)
                .cloned()
                .collect();
            let refs: Vec<_> = all.iter().collect();
            let slow = refs.iter().find(|c| judge(c, &refs) == Finding::Slow);
            let v = if let Some(c) = slow {
                let (name, speed) = (&c.label, c.speed.label());
                bench::Verdict {
                    word: l.t("It is the cable.", "To wina kabla.").into(),
                    line: match l.0 {
                        true => format!("„{name}” daje tylko {speed}."),
                        false => format!("“{name}” only reaches {speed}."),
                    },
                    why: l
                        .t(
                            "The same drive in the same port was faster with another cable.",
                            "Ten sam nośnik w tym samym porcie był szybszy na innym kablu.",
                        )
                        .into(),
                    alone: false,
                }
            } else if same_link(&refs) {
                bench::Verdict {
                    word: l.t("No difference.", "Bez różnicy.").into(),
                    line: l.t("The cables reach the same link speed.", "Kable dają tę samą prędkość łącza.").into(),
                    why: l
                        .t(
                            "If the drive is still slow, look at the port or the drive itself.",
                            "Jeśli nośnik nadal jest wolny, przyjrzyj się portowi albo samemu nośnikowi.",
                        )
                        .into(),
                    alone: false,
                }
            } else if all.len() > 1 {
                bench::Verdict {
                    word: l.t("Not comparable.", "Nie da się porównać.").into(),
                    line: l
                        .t("These results come from different ports.", "Te wyniki są z różnych portów.")
                        .into(),
                    why: l
                        .t(
                            "Measure both cables in one port. Otherwise the port can make the difference.",
                            "Zmierz oba kable w jednym porcie. Inaczej różnicę może robić sam port.",
                        )
                        .into(),
                    alone: false,
                }
            } else {
                bench::Verdict {
                    word: l.t("Which cable?", "Który kabel?").into(),
                    line: String::new(),
                    why: l
                        .t(
                            "Many USB-C cables carry only USB 2 data and look exactly like fast ones. Measure one, swap it and measure the other.",
                            "Wiele kabli USB-C przenosi dane tylko w USB 2, a wygląda dokładnie tak jak szybkie. Zmierz jeden, zamień i zmierz drugi.",
                        )
                        .into(),
                    alone: false,
                }
            };
            y = bench::headline(&p, r, y, &v, pal) + 36.;
            let top = all.iter().filter_map(|c| c.read).fold(1., f64::max);
            let mut remove = None;
            let mut y_end = y;
            for c in &all {
                let y = y_end;
                let speed = pal.speed(c.speed);
                // The cable itself, as thick as what it lets through.
                let best = gauge(c.speed.max(c.max_speed)) + 5.;
                let ends = [r.left() + 34., r.center().x, r.right() - 34.];
                let line = ends.map(|x| pos2(x, y + 6.));
                let ink = if judge(c, &refs) == Finding::Full {
                    speed
                } else {
                    ORANGE
                };
                tube(&p, &line, best, gauge(c.speed), ink, pal);
                // A plug on both ends.
                for (x, out) in [(ends[0], -1.), (ends[2], 1.)] {
                    let at = pos2(x + out * 27., y + 6.);
                    let tip = Rect::from_center_size(at, vec2(14., 9.));
                    let steel = Color32::from_rgb(158, 166, 174);
                    let edge = Stroke::new(1.0_f32, Color32::from_black_alpha(110));
                    p.rect(tip, 2, steel, edge, StrokeKind::Inside);
                    let at = pos2(x + out * 9., y + 6.);
                    let grip = Rect::from_center_size(at, vec2(26., best.max(14.) + 4.));
                    p.rect_filled(grip, 5, Color32::from_rgb(38, 43, 50));
                    let shine = Rect::from_min_size(grip.min + vec2(4., 2.), vec2(18., 1.5));
                    p.rect_filled(shine, 1, Color32::from_white_alpha(70));
                }
                let y = y + best * 0.5 + 8.;
                text(&p, pos2(r.left(), y + 27.), &c.label, 17., true, pal.ink);
                let (say, ink) = match judge(c, &refs) {
                    Finding::Slow => (
                        l.t("slower than the other", "wolniejszy od drugiego"),
                        pal.warn,
                    ),
                    Finding::Suspect => (
                        l.t("below what the drive can do", "poniżej możliwości nośnika"),
                        pal.warn,
                    ),
                    Finding::Full => (l.t("full link speed", "pełna prędkość łącza"), pal.good),
                    Finding::Unknown => (
                        l.t("link speed unknown", "nieznana prędkość łącza"),
                        pal.sub,
                    ),
                };
                let note = format!("{}, {}", self.place(&c.port), l.when(c.timestamp));
                text(&p, pos2(r.left(), y + 49.), &note, 12., false, pal.sub);
                let x = r.left() + r.width() * 0.36;
                text(
                    &p,
                    pos2(x, y + 27.),
                    c.speed.label(),
                    17.,
                    true,
                    pal.speed_text(c.speed),
                );
                text(&p, pos2(x, y + 49.), say, 12., false, ink);
                let x = r.left() + r.width() * 0.6;
                let w = r.right() - x - 48.;
                for (i, (v, name)) in [
                    (c.read, l.t("read", "odczyt")),
                    (c.write, l.t("write", "zapis")),
                ]
                .into_iter()
                .enumerate()
                {
                    let Some(v) = v else { continue };
                    let y = y + 27. + 22. * i as f32;
                    text(&p, pos2(x, y), name, 12., false, pal.sub);
                    right(
                        &p,
                        pos2(r.right() - 48., y),
                        &l.rate(v),
                        13.5,
                        true,
                        pal.ink,
                    );
                    let bar = rect(x + 52., y - 4., w - 108., 8.);
                    vial(&p, bar, (v / top) as f32, speed, pal);
                }
                let area = rect(r.right() - 36., y + 20., 36., 36.);
                let id = c.timestamp;
                let trash = ui.push_id(id, |ui| {
                    icon_button(
                        ui,
                        icons::Icon::Trash,
                        area,
                        l.t("Remove", "Usuń"),
                        false,
                        pal,
                    )
                });
                if trash.inner.clicked() {
                    remove = Some(id)
                }
                y_end += 110.;
            }
            if let Some(id) = remove {
                self.cables.retain(|c| c.timestamp != id);
                if let Some(db) = &self.store
                    && let Err(e) = db.remove_cable(id)
                {
                    self.trouble(e)
                }
            }
            y_end - r.top()
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_comparison_in_one_port_blames_the_cable() {
        let cable = |port: &str, speed| Cable {
            device: "ssd".into(),
            port: port.into(),
            speed,
            max_speed: Speed::Plus,
            ..Default::default()
        };
        let (fast, slow) = (cable("1", Speed::Plus), cable("1", Speed::High));
        assert_eq!(judge(&slow, &[&fast, &slow]), Finding::Slow);
        assert_eq!(judge(&fast, &[&fast, &slow]), Finding::Full);
        let elsewhere = cable("2", Speed::Plus);
        assert_eq!(judge(&slow, &[&elsewhere, &slow]), Finding::Suspect);
        assert!(!same_link(&[&elsewhere, &slow]) && same_link(&[&slow, &fast, &slow]));
    }
}
