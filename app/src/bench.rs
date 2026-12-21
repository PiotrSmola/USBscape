//! Speed test: options on the left, a verdict in plain words on the right.
use crate::{glass::*, icons::*, theme::*, widgets::*, *};
use disk_bench::{Grade, MIB, Phase, Report};
use egui::*;
use usb_core::{Device, Port, Speed};

/// Chart geometry of the last frame, for the lens that rides on the curve.
#[derive(Clone)]
pub struct Plot {
    area: Rect,
    time: f32,
    max: f32,
    samples: Vec<Sample>,
}
impl Plot {
    fn new(area: Rect, samples: &[Sample], limit: f32) -> Self {
        let top = samples.iter().map(|s| s.mbs).fold(limit, f32::max).max(1.);
        // A round axis: 1, 1.5, 2, 3, 4, 6 or 8 times a power of ten.
        let power = 10f32.powf((top * 1.08).log10().floor());
        let max = [1., 1.2, 1.6, 2., 3., 4., 6., 8., 10.]
            .into_iter()
            .map(|k| k * power)
            .find(|m| *m >= top * 1.08)
            .unwrap_or(top);
        // Thousands of samples do not fit into a few hundred pixels.
        let step = (samples.len() / 700).max(1);
        Self {
            area,
            time: samples.last().map_or(10., |s| s.second.max(1.)),
            max,
            samples: samples.iter().step_by(step).cloned().collect(),
        }
    }
    fn at(&self, second: f32, mbs: f32) -> Pos2 {
        pos2(
            self.area.left() + self.area.width() * second / self.time,
            self.area.bottom() - self.area.height() * mbs / self.max,
        )
    }
    fn nearest(&self, x: f32) -> Option<&Sample> {
        let second = (x - self.area.left()) / self.area.width() * self.time;
        self.samples.iter().min_by(|a, b| {
            (a.second - second)
                .abs()
                .total_cmp(&(b.second - second).abs())
        })
    }
}
/// Distance between time labels that gives three to six of them.
fn tick(span: f32) -> f32 {
    let all = [0.5, 1., 2., 5., 10., 15., 20., 30., 60., 120., 300.];
    all.into_iter().find(|s| span / s <= 6.).unwrap_or(600.)
}
fn mean(samples: &[Sample], write: bool) -> Option<f32> {
    let v: Vec<_> = samples
        .iter()
        .filter(|s| s.write == write)
        .map(|s| s.mbs)
        .collect();
    (v.len() >= 8).then(|| v.iter().sum::<f32>() / v.len() as f32)
}
/// Curves with the link limit and average labels. `r` includes the axes.
pub fn chart(p: &Painter, r: Rect, report: &Report, speed: Speed, l: Lang, pal: Palette) -> Plot {
    let limit = speed.reference_mbs() as f32;
    let area = Rect::from_min_max(r.min + vec2(0., 24.), r.max - vec2(0., 26.));
    let plot = Plot::new(area, &report.samples, limit);
    let hair = Stroke::new(1.0_f32, pal.line);
    text(
        p,
        pos2(area.left() - 40., r.top() + 6.),
        "MB/s",
        11.5,
        false,
        pal.sub,
    );
    for i in 0..=4 {
        let v = plot.max * i as f32 / 4.;
        let y = plot.at(0., v).y;
        p.hline(area.x_range(), y, hair);
        let s = if plot.max < 10. {
            format!("{v:.1}")
        } else {
            format!("{v:.0}")
        };
        right(p, pos2(area.left() - 10., y), &s, 11.5, false, pal.sub);
    }
    let (unit, name) = if plot.time > 180. {
        (60., "min")
    } else {
        (1., "s")
    };
    let step = tick(plot.time / unit);
    for i in 0..=(plot.time / unit / step + 0.001) as usize {
        let t = i as f32 * step;
        let x = plot.at(t * unit, 0.).x;
        centered(
            p,
            pos2(x, area.bottom() + 16.),
            &format!("{t} {name}"),
            11.5,
            false,
            pal.sub,
        );
    }
    if limit > 0. {
        let y = plot.at(0., limit).y;
        let ends = [pos2(area.left(), y), pos2(area.right(), y)];
        p.extend(Shape::dashed_line(
            &ends,
            Stroke::new(1.0_f32, pal.sub),
            5.,
            5.,
        ));
        let s = format!(
            "{} {} ≈ {limit:.0} MB/s",
            l.t("link limit", "limit łącza"),
            speed.label()
        );
        right(p, pos2(area.right() - 6., y - 11.), &s, 12., false, pal.sub);
    }
    for write in [false, true] {
        let c = if write {
            pal.speed(Speed::Plus)
        } else {
            pal.speed(Speed::High)
        };
        let mut mesh = Mesh::default();
        let mut lines: Vec<Vec<Pos2>> = vec![vec![]];
        let mut before: Option<usize> = None;
        for (i, s) in plot
            .samples
            .iter()
            .enumerate()
            .filter(|s| s.1.write == write)
        {
            let v = plot.at(s.second, s.mbs);
            if before.is_some_and(|b| b + 1 != i) {
                lines.push(vec![])
            }
            let n = mesh.vertices.len() as u32;
            mesh.colored_vertex(v, c.gamma_multiply(0.17));
            mesh.colored_vertex(pos2(v.x, area.bottom()), c.gamma_multiply(0.10));
            if before.is_some_and(|b| b + 1 == i) {
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
            if let Some(line) = lines.last_mut() {
                line.push(v)
            }
            before = Some(i);
        }
        p.add(mesh);
        for line in lines.into_iter().filter(|v| v.len() > 1) {
            p.add(Shape::line(line, Stroke::new(2.4_f32, c)));
        }
        let about = l.t("about", "ok.");
        let label = |from: f32, to: f32, mbs: f32| {
            let v = plot.at((from + to) * 0.5, mbs);
            let name = if write {
                l.t("write", "zapis")
            } else {
                l.t("read", "odczyt")
            };
            let s = format!("{name} {about} {mbs:.0} MB/s");
            let ink = if write {
                pal.good
            } else {
                pal.speed(Speed::High)
            };
            // Under the curve if the limit line runs where the label would be.
            let line = plot.at(0., limit).y;
            let near = limit > 0. && (v.y - 15. - line).abs() < 13.;
            let y = if near || v.y - 24. < area.top() {
                v.y + 17.
            } else {
                v.y - 15.
            };
            centered(p, pos2(v.x, y), &s, 12., true, ink);
        };
        if write && let Some(d) = report.slowdown() {
            label(0., d.second, d.before);
            label(d.second, plot.time, d.after);
        } else if let Some(m) = mean(&plot.samples, write) {
            let own = || {
                plot.samples
                    .iter()
                    .filter(|s| s.write == write)
                    .map(|s| s.second)
            };
            let (a, b) = (own().fold(f32::MAX, f32::min), own().fold(0., f32::max));
            label(a, b, m);
        }
    }
    plot
}
/// The numbers of a finished test, separated by hairlines.
pub fn metrics(p: &Painter, r: Rect, report: &Report, l: Lang, pal: Palette) {
    let n = report.metrics.len().min(4);
    let w = r.width() / 4.;
    // Sequential first, then random, reading before writing.
    let mut order: Vec<_> = report.metrics.iter().collect();
    order.sort_by_key(|m| (m.block == 4096, std::cmp::Reverse(m.queue), m.write));
    for (i, m) in order.into_iter().take(4).enumerate() {
        let x = r.left() + w * i as f32;
        let name = match (m.block == 4096, m.write) {
            (false, false) => l.t("Sequential read", "Odczyt sekwencyjny"),
            (false, true) => l.t("Sequential write", "Zapis sekwencyjny"),
            (true, false) => l.t("Random read", "Odczyt losowy"),
            (true, true) => l.t("Random write", "Zapis losowy"),
        };
        let block = if m.block == 4096 { "4 KiB" } else { "1 MiB" };
        let mut note = format!("MB/s · {block}, {} {}", l.t("queue", "kolejka"), m.queue);
        if w < 165. {
            note = format!("MB/s · {block}")
        }
        cropped(p, pos2(x, r.top() + 8.), name, 12., w - 26., true, pal.sub);
        text(
            p,
            pos2(x, r.top() + 36.),
            &l.rate(m.mbs),
            35.,
            true,
            pal.ink,
        );
        cropped(
            p,
            pos2(x, r.top() + 64.),
            &note,
            12.,
            w - 26.,
            false,
            pal.sub,
        );
        if i + 1 < n {
            let line = Stroke::new(1.0_f32, pal.line);
            p.vline(x + w - 22., r.top()..=r.top() + 70., line);
        }
    }
}
pub struct Verdict {
    pub word: String,
    pub line: String,
    pub why: String,
    pub color: Color32,
}
pub fn verdict(t: &Record, max: Option<Speed>, l: Lang, pal: Palette) -> Verdict {
    let pl = l.0;
    let r = &t.result;
    let name = &t.name;
    let link = t.speed.label();
    let best = r
        .metrics
        .iter()
        .filter(|m| u64::from(m.block) == MIB)
        .map(|m| m.mbs)
        .fold(0., f64::max);
    let part = (best / t.speed.reference_mbs().max(0.1) * 100.).min(100.);
    let held = max.is_some_and(|m| m > t.speed);
    let (word, color, line) = match r.grade(t.speed) {
        _ if r.profile == Profile::Capacity => (
            l.t("Genuine.", "Prawdziwy."),
            pal.good,
            if pl {
                format!("{name} naprawdę mieści {}.", l.size(r.bytes))
            } else {
                format!("{name} really holds {}.", l.size(r.bytes))
            },
        ),
        Grade::Unknown => (l.t("Done.", "Gotowe."), pal.ink, format!("{name}.")),
        _ if held => (
            l.t("Held back.", "Ograniczony."),
            pal.warn,
            if pl {
                format!("{name} jest na wolnym łączu {link}.")
            } else {
                format!("{name} is on a slow {link} link.")
            },
        ),
        Grade::Fast => (
            l.t("Fast.", "Szybki."),
            pal.good,
            if pl {
                format!("{name} wykorzystuje pełne łącze {link}.")
            } else {
                format!("{name} uses the full {link} link.")
            },
        ),
        g => (
            if g == Grade::Average {
                l.t("Average.", "Przeciętny.")
            } else {
                l.t("Slow.", "Wolny.")
            },
            if g == Grade::Average {
                pal.ink
            } else {
                pal.warn
            },
            if pl {
                format!("{name} wykorzystuje {part:.0}% łącza {link}.")
            } else {
                format!("{name} uses {part:.0}% of its {link} link.")
            },
        ),
    };
    let why = if let Some(d) = r.slowdown() {
        let (n, after) = (l.size(d.bytes), d.after);
        if pl {
            format!(
                "Po około {n} ciągłego zapisu prędkość spada do {after:.0} MB/s. To koniec szybkiej pamięci podręcznej samego dysku, nie wina portu ani kabla."
            )
        } else {
            format!(
                "After about {n} of continuous writing the speed falls to {after:.0} MB/s. That is the drive running out of its fast cache, not the port or cable."
            )
        }
    } else if held {
        let max = max.unwrap_or_default().label();
        if pl {
            format!(
                "Ten nośnik potrafi {max}. Przełóż go do szybszego portu lub zmień kabel i powtórz test."
            )
        } else {
            format!("This drive can do {max}. Use a faster port or another cable and test again.")
        }
    } else if r.unsteady() {
        l.t(
            "The passes differ a lot. An antivirus or another program may have used the drive during the test.",
            "Kolejne pomiary mocno się różnią. Możliwe, że w czasie testu z nośnika korzystał antywirus lub inny program.",
        )
        .into()
    } else if r.profile == Profile::Capacity {
        l.t(
            "Everything that was written came back unchanged.",
            "Wszystko, co zostało zapisane, wróciło bez zmian.",
        )
        .into()
    } else if matches!(r.grade(t.speed), Grade::Average | Grade::Slow) {
        l.t(
            "The link has room to spare, so the drive itself sets the pace.",
            "Łącze ma zapas, więc tempo wyznacza sam nośnik.",
        )
        .into()
    } else {
        l.t(
            "Port and cable are not limiting it. The endurance test shows how it behaves while copying large files.",
            "Port i kabel niczego nie ograniczają. Test wytrzymałości pokaże, jak radzi sobie z kopiowaniem dużych plików.",
        )
        .into()
    };
    Verdict {
        word: word.into(),
        line,
        why,
        color,
    }
}
/// "Fast. The drive uses its full link." Returns the next y.
pub fn headline(p: &Painter, r: Rect, y: f32, v: &Verdict, pal: Palette) -> f32 {
    let w = text(p, pos2(r.left(), y + 28.), &v.word, 45., true, v.color);
    let full = galley(p, &v.line, 19.5, true, pal.ink, 2000.).size().x;
    if full > r.width() - w - 17. {
        // Too long to stand beside the word.
        let h = para(
            p,
            pos2(r.left(), y + 60.),
            &v.line,
            19.5,
            true,
            r.width(),
            pal.ink,
        );
        let y = y + 66. + h;
        return y + para(
            p,
            pos2(r.left(), y),
            &v.why,
            13.5,
            false,
            r.width().min(760.),
            pal.sub,
        );
    }
    cropped(
        p,
        pos2(r.left() + w + 17., y + 37.),
        &v.line,
        19.5,
        r.width() - w - 17.,
        true,
        pal.ink,
    );
    let w = r.width().min(760.);
    y + 62. + para(p, pos2(r.left(), y + 62.), &v.why, 13.5, false, w, pal.sub)
}
impl App {
    pub fn bench_view(&mut self, ui: &mut Ui, r: Rect) {
        let snap = self.snap.clone();
        let volumes = snap.volumes();
        if !volumes.iter().any(|v| v.2.guid == self.bench.target)
            && let Some(v) = volumes.first()
            && self.bench.active.is_none()
            // While cables are swapped the drive is away for a moment.
            && (!self.bench.cables || self.bench.target.is_empty())
        {
            self.bench.target = v.2.guid.clone()
        }
        let wide = r.width() > 1180.;
        let left = rect(24., 0., if wide { 340. } else { 296. }, r.height() - 86.);
        let gap = if wide { 106. } else { 76. };
        let right = Rect::from_min_max(
            pos2(left.right() + gap, 0.),
            pos2(r.right() - if wide { 60. } else { 28. }, r.bottom()),
        );
        self.plot = None;
        self.bench_options(ui, left, &volumes);
        if self.bench.cables {
            self.cable_view(ui, right)
        } else {
            self.bench_result(ui, right, &volumes)
        }
    }
    fn bench_options(&mut self, ui: &mut Ui, r: Rect, volumes: &[(&Port, &Device, &Volume)]) {
        let (l, pal) = (self.lang, self.pal);
        let running = self.bench.active.is_some();
        scroll(ui, "options", r, |ui, r| {
            let p = ui.painter().clone();
            let mut y = 119.;
            y += r.top();
            text(
                &p,
                pos2(r.left(), y),
                l.t("Speed test", "Test prędkości"),
                32.,
                true,
                pal.ink,
            );
            y += 37.;
            let modes = [
                (false, l.t("Drive", "Nośnik")),
                (true, l.t("Compare cables", "Porównaj kable")),
            ];
            let mut cables = self.bench.cables;
            words(
                ui,
                "bench-mode",
                pos2(r.left(), y),
                &mut cables,
                &modes,
                pal,
            );
            if !running {
                self.bench.cables = cables
            }
            y += 36.;
            text(
                &p,
                pos2(r.left(), y),
                l.t("Drive", "Nośnik"),
                12.,
                true,
                pal.sub,
            );
            y += 10.;
            if volumes.is_empty() {
                let s = l.t(
                    "Plug in a USB drive that shows up in your file manager.",
                    "Podłącz nośnik USB, który widać w menedżerze plików.",
                );
                y += 10.
                    + para(
                        &p,
                        pos2(r.left(), y + 6.),
                        s,
                        13.5,
                        false,
                        r.width(),
                        pal.sub,
                    );
            }
            for (_, d, v) in volumes {
                let (note, c) = if d.limited() {
                    let s = format!(
                        "{} {}, {} {}",
                        l.t("link", "łącze"),
                        d.speed.label(),
                        l.t("can do", "potrafi"),
                        d.max_speed.label()
                    );
                    (s, pal.warn)
                } else {
                    let free = l.t("free", "wolne");
                    let s = format!(
                        "{} {}, {free} {}",
                        l.t("link", "łącze"),
                        d.speed.label(),
                        l.size(v.free)
                    );
                    (s, pal.sub)
                };
                let name = format!("{} · {}", d.id.name, v.drive);
                let on = v.guid == self.bench.target;
                let area = rect(r.left(), y, r.width() - 6., 53.);
                if choice(ui, ("drive", &v.guid), area, on, [&name, &note], c, pal) && !running {
                    self.bench.target = v.guid.clone();
                    self.bench.result = None;
                    self.bench.error = None;
                }
                y += 53.;
            }
            if self.bench.cables {
                y += 30.;
                y = self.cable_options(ui, r, y);
                return y - r.top();
            }
            y += 32.;
            text(
                &p,
                pos2(r.left(), y),
                l.t("Test", "Rodzaj testu"),
                12.,
                true,
                pal.sub,
            );
            y += 10.;
            for (profile, note) in [
                (
                    Profile::Quick,
                    l.t(
                        "2 measurements, 270 MB, about 20 s",
                        "2 pomiary, 270 MB, ok. 20 s",
                    ),
                ),
                (
                    Profile::Standard,
                    l.t(
                        "6 measurements, 1 GB, about 2 min",
                        "6 pomiarów, 1 GB, ok. 2 min",
                    ),
                ),
                (
                    Profile::Endurance,
                    l.t(
                        "continuous write with a chart, up to 20 min",
                        "ciągły zapis z wykresem, do 20 min",
                    ),
                ),
                (
                    Profile::Capacity,
                    l.t(
                        "finds counterfeits, fills the free space",
                        "wykrywa podróbki, zapełnia wolne miejsce",
                    ),
                ),
                #[cfg(windows)]
                (
                    Profile::RawRead,
                    l.t(
                        "reads the disk itself, needs admin rights",
                        "czyta sam dysk, wymaga administratora",
                    ),
                ),
            ] {
                let area = rect(r.left(), y, r.width() - 6., 53.);
                let on = self.bench.profile == profile;
                let name = l.profile(profile);
                if choice(ui, ("profile", name), area, on, [name, note], pal.sub, pal) && !running {
                    self.bench.profile = profile;
                    self.bench.error = None;
                }
                y += 53.;
            }
            y += 20.;
            draw(
                &p,
                Icon::Shield,
                pos2(r.left() + 8., y + 10.),
                17.,
                2.,
                pal.ink,
            );
            let s = l.t(
                "The test writes only its own temporary file and deletes it afterwards. Your files stay untouched.",
                "Test zapisuje tylko własny plik tymczasowy i usuwa go po zakończeniu. Twoje pliki nie są ruszane.",
            );
            y += para(
                &p,
                pos2(r.left() + 26., y),
                s,
                12.5,
                false,
                r.width() - 34.,
                pal.sub,
            );
            y + 20. - r.top()
        });
        let button = rect(r.left(), r.bottom() + 16., r.width(), 50.);
        self.start_button(ui, button, volumes);
    }
    fn start_button(&mut self, ui: &mut Ui, r: Rect, volumes: &[(&Port, &Device, &Volume)]) {
        let (l, pal) = (self.lang, self.pal);
        if let Some((_, stop)) = &self.bench.active {
            if primary(ui, "stop", r, l.t("Stop test", "Przerwij test"), pal) {
                stop.store(true, Ordering::Relaxed)
            }
            return;
        }
        let Some((p, d, v)) = volumes.iter().find(|v| v.2.guid == self.bench.target) else {
            disabled(ui, r, l.t("Select a drive", "Wybierz nośnik"), pal);
            return;
        };
        if self.replay && !self.demo {
            disabled(
                ui,
                r,
                l.t("Recorded data, read-only", "Zapis, tylko do odczytu"),
                pal,
            );
            return;
        }
        let name = if self.bench.cables {
            l.t("Measure this cable", "Zmierz ten kabel")
        } else if self.history.iter().any(|t| t.device == d.key()) {
            l.t("Test again", "Testuj ponownie")
        } else {
            l.t("Start test", "Rozpocznij test")
        };
        if !primary(ui, "start", r, name, pal) {
            return;
        }
        let profile = if self.bench.cables {
            Profile::Quick
        } else {
            self.bench.profile
        };
        match profile.bytes(v.free) {
            _ if v.system => self.bench.error = Some(Failure::System),
            Err(e) => self.bench.error = Some(e),
            Ok(bytes) => {
                self.cable.running = self.bench.cables;
                let record = Record {
                    device: d.key(),
                    port: p.key.clone(),
                    name: d.id.name.clone(),
                    speed: d.speed,
                    result: Report {
                        profile,
                        bytes,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                self.bench.consent = Some(Consent {
                    target: TestTarget {
                        volume: (*v).clone(),
                        record,
                    },
                    bytes,
                    typed: String::new(),
                    checked: false,
                });
            }
        }
    }
    pub fn bench_error(&self, p: &Painter, r: Rect, y: f32) -> f32 {
        let Some(e) = &self.bench.error else { return y };
        let (l, pal) = (self.lang, self.pal);
        let mut h = para(
            p,
            pos2(r.left() + 16., y),
            l.failure(e),
            15.,
            true,
            r.width() - 16.,
            pal.warn,
        );
        if let Failure::Io(s) = e {
            h += para(
                p,
                pos2(r.left() + 16., y + h + 2.),
                s,
                12.5,
                false,
                r.width() - 16.,
                pal.sub,
            );
        }
        p.rect_filled(rect(r.left(), y, 3., h), 1, ORANGE);
        y + h + 24.
    }
    fn bench_result(&mut self, ui: &mut Ui, r: Rect, volumes: &[(&Port, &Device, &Volume)]) {
        let (l, pal) = (self.lang, self.pal);
        let selected = volumes
            .iter()
            .find(|v| v.2.guid == self.bench.target)
            .copied();
        let tall = r.height();
        scroll(ui, "result", r, |ui, r| {
            let p = ui.painter().clone();
            let mut y = self.bench_error(&p, r, r.top() + 100.);
            if let Some((t, _)) = &self.bench.active {
                return self.bench_running(&p, r, y, tall, t.record.clone()) - r.top();
            }
            // Without a fresh result, the last one for this drive is more useful
            // than an empty page.
            let key = selected.map(|v| v.1.key());
            let past = || {
                self.history
                    .iter()
                    .find(|t| Some(&t.device) == key.as_ref())
            };
            let Some(t) = self.bench.result.clone().or_else(|| past().cloned()) else {
                if let Some((p0, d, _)) = selected {
                    let tip = self.verdict(p0, d);
                    let v = Verdict {
                        word: l.t("Ready.", "Gotowy.").into(),
                        line: d.id.name.clone(),
                        why: format!("{} {}", tip.title, tip.body),
                        color: pal.ink,
                    };
                    y = headline(&p, r, y, &v, pal) + 30.;
                    let bar = rect(r.left(), y, r.width().min(430.), 30.);
                    speed_bar(&p, bar, d.speed, d.max_speed, pal);
                    y += 60.;
                }
                return y - r.top();
            };
            let device = selected.filter(|v| v.1.key() == t.device).map(|v| v.1);
            let v = verdict(&t, device.map(|d| d.max_speed), l, pal);
            y = headline(&p, r, y, &v, pal) + 24.;
            metrics(&p, rect(r.left(), y, r.width(), 72.), &t.result, l, pal);
            y += 104.;
            if t.result.samples.len() > 3 {
                text(
                    &p,
                    pos2(r.left(), y),
                    l.t("Speed over time", "Prędkość w czasie"),
                    15.,
                    true,
                    pal.ink,
                );
                let s = format!(
                    "{}, {}",
                    l.profile(t.result.profile).to_lowercase(),
                    l.when(t.timestamp)
                );
                right(&p, pos2(r.right(), y), &s, 12., false, pal.sub);
                y += 28.;
                let h = (tall - y + r.top() - 176.).clamp(200., 380.);
                let area = rect(r.left(), y, r.width(), h);
                self.plot = Some(chart(&p, area, &t.result, t.speed, l, pal));
                y += h + 30.;
            } else {
                let s = format!("{} · {}", l.profile(t.result.profile), l.when(t.timestamp));
                text(&p, pos2(r.left(), y), &s, 12.5, false, pal.sub);
                y += 38.;
            }
            y = self.other_ports(&p, r, y, &t);
            let links = [
                (
                    "png",
                    Icon::Image,
                    l.t("Save as image", "Zapisz jako obraz"),
                ),
                ("csv", Icon::Table, l.t("Save as CSV", "Zapisz jako CSV")),
            ];
            let mut x = r.left();
            for (kind, icon, name) in links {
                draw(&p, icon, pos2(x + 8., y), 17., 2., pal.ink);
                let res = link(ui, kind, pos2(x + 24., y), name, pal.ink);
                x = res.rect.right() + 22.;
                if res.clicked() {
                    self.export(&t, &v, kind)
                }
            }
            y + 34. - r.top()
        });
    }
    pub fn bench_running(&mut self, p: &Painter, r: Rect, mut y: f32, tall: f32, t: Record) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let now = self.bench.samples.last().map(|s| s.mbs).unwrap_or_default();
        let g = self.bench.progress.as_ref();
        let phase = match g.map(|g| g.phase) {
            None | Some(Phase::Prepare) => l.t("Preparing", "Przygotowanie"),
            Some(Phase::Warmup) => l.t("Warming up", "Rozgrzewka"),
            Some(Phase::Write) => l.t("Writing", "Zapis"),
            Some(Phase::Read) => l.t("Reading", "Odczyt"),
            Some(Phase::Verify) => l.t("Verifying", "Sprawdzanie"),
        };
        let line = match g {
            Some(g) if g.block > 0 => {
                let block = if g.block == 4096 { "4 KiB" } else { "1 MiB" };
                format!("{phase}: {block}, {} {}", l.t("queue", "kolejka"), g.queue)
            }
            _ => phase.into(),
        };
        let w = text(
            p,
            pos2(r.left(), y + 28.),
            &format!("{now:.0}"),
            58.,
            true,
            pal.ink,
        );
        text(
            p,
            pos2(r.left() + w + 12., y + 42.),
            "MB/s",
            15.,
            true,
            pal.sub,
        );
        y += 74.;
        text(
            p,
            pos2(r.left(), y),
            &format!("{} · {line}", t.name),
            14.,
            false,
            pal.sub,
        );
        let done = g.map(|g| g.fraction).unwrap_or_default().clamp(0., 1.);
        right(
            p,
            pos2(r.right(), y),
            &format!("{:.0}%", done * 100.),
            14.,
            true,
            pal.ink,
        );
        y += 20.;
        let bar = rect(r.left(), y, r.width(), 6.);
        p.rect_filled(bar, 3, pal.line);
        let part = Rect::from_min_size(bar.min, vec2(bar.width() * done, 6.));
        p.rect_filled(part, 3, pal.speed(t.speed));
        y += 44.;
        let h = (tall - y + r.top() - 60.).clamp(200., 460.);
        let report = Report {
            samples: self.bench.samples.clone(),
            ..Default::default()
        };
        let area = rect(r.left(), y, r.width(), h);
        self.plot = Some(chart(p, area, &report, t.speed, l, pal));
        y + h + 20.
    }
    /// The newest result of this drive for every port it was tested in.
    fn other_ports(&self, p: &Painter, r: Rect, y: f32, t: &Record) -> f32 {
        let (l, pal) = (self.lang, self.pal);
        let mut ports: Vec<&Record> = Vec::new();
        for h in self.history.iter().filter(|h| h.device == t.device) {
            if !h.result.metrics.is_empty() && !ports.iter().any(|o| o.port == h.port) {
                ports.push(h)
            }
        }
        if ports.len() < 2 {
            return y + 6.;
        }
        let title = l.t(
            "Same drive in other ports",
            "Ten sam nośnik w innych portach",
        );
        text(p, pos2(r.left(), y), title, 15., true, pal.ink);
        let of = |t: &Record, write| {
            let m = t.result.metrics.iter().find(|m| m.write == write);
            m.map(|m| m.mbs).unwrap_or_default()
        };
        let top = ports.iter().map(|t| of(t, false)).fold(1., f64::max);
        let w = (r.width() + 28.) / 3.;
        for (i, h) in ports.iter().take(3).enumerate() {
            let x = r.left() + w * i as f32;
            let area = rect(x, y + 20., w - 28., 34.);
            let pair = format!("{} / {}", l.rate(of(h, false)), l.rate(of(h, true)));
            let used = right(p, pos2(area.right(), y + 30.), &pair, 13., false, pal.ink);
            let name = self.place(&h.port);
            cropped(
                p,
                pos2(x, y + 30.),
                &name,
                13.,
                area.width() - used - 10.,
                true,
                pal.ink,
            );
            let bar = rect(x, y + 45., area.width(), 6.);
            p.rect_filled(bar, 3, pal.line);
            let part = (of(h, false) / top) as f32;
            let fill = Rect::from_min_size(bar.min, vec2((bar.width() * part).max(6.), 6.));
            p.rect_filled(fill, 3, pal.speed(h.speed));
        }
        let note = l.t(
            "Read / write in MB/s, from your history",
            "Odczyt / zapis w MB/s, z historii testów",
        );
        text(p, pos2(r.left(), y + 70.), note, 12., false, pal.sub);
        y + 104.
    }
    /// A lens on the curve: at a sudden slowdown, or wherever the pointer is.
    pub fn bench_glass(&mut self, ui: &mut Ui, r: Rect, busy: bool) {
        let Some(plot) = self.plot.clone() else {
            return;
        };
        let (l, pal, ctx) = (self.lang, self.pal, ui.ctx().clone());
        let hover = ctx
            .pointer_hover_pos()
            .filter(|m| !busy && plot.area.contains(*m) && m.y > 80.)
            .and_then(|m| plot.nearest(m.x));
        let past = self.bench.active.is_none().then(|| {
            let key = &self.bench.target;
            let device = self.snap.volumes().into_iter().find(|v| v.2.guid == *key)?;
            let key = device.1.key();
            let shown = self.bench.result.as_ref();
            shown
                .or_else(|| self.history.iter().find(|t| t.device == key))?
                .result
                .slowdown()
        });
        let (sample, label) = if let Some(s) = hover {
            let label = format!(
                "{} s: {} MB/s",
                l.rate(s.second.into()),
                l.rate(s.mbs.into())
            );
            (plot.at(s.second, s.mbs), label)
        } else if let Some(d) = past.flatten() {
            let label = if l.0 {
                format!("{:.0}. s: spadek do {:.0} MB/s", d.second, d.after)
            } else {
                format!("{:.0} s: drops to {:.0} MB/s", d.second, d.after)
            };
            (plot.at(d.second, (d.before + d.after) * 0.5), label)
        } else {
            ctx.data_mut(|d| d.insert_temp(Id::new("curve-on"), false));
            return;
        };
        let id = Id::new("curve");
        if !ctx
            .data(|d| d.get_temp::<bool>(Id::new("curve-on")))
            .unwrap_or_default()
        {
            set_spring(&ctx, id.with("x"), sample.x);
            set_spring(&ctx, id.with("y"), sample.y);
        }
        ctx.data_mut(|d| d.insert_temp(Id::new("curve-on"), true));
        let motion = self.motion();
        let x = spring(&ctx, id.with("x"), sample.x, motion, 420., 34.).0;
        let y = spring(&ctx, id.with("y"), sample.y, motion, 420., 34.).0;
        let c = pos2(x, y);
        let radius = 58.;
        let w = galley(ui.painter(), &label, 13., true, pal.ink, 400.)
            .size()
            .x
            + 34.;
        let flip = c.x + radius + w > r.right() - 10.;
        let left = if flip {
            c.x - radius * 0.62 - w
        } else {
            c.x + radius * 0.62
        };
        let tag = rect(left, (c.y - radius - 26.).max(84.), w, 40.);
        self.capture(
            ui,
            1,
            &[tag, Rect::from_center_size(c, Vec2::splat(radius * 2.))],
        );
        let look = Look {
            level: 1,
            ..self.look(22., 26.)
        };
        let blobs = [Blob::lens(c, radius), Blob::pane(tag, 18.).tint(0.66)];
        pour(
            ui.painter(),
            self.engine.as_ref(),
            self.finish(),
            &blobs,
            &look,
        );
        centered(ui.painter(), tag.center(), &label, 13., true, pal.ink);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn axis_is_round_and_above_the_data() {
        assert_eq!([3., 20., 90., 171.].map(tick), [0.5, 5., 15., 30.]);
        for (top, max) in [(948., 1200.), (41., 60.), (0.4, 1.2), (2050., 3000.)] {
            let s = [Sample {
                second: 1.,
                mbs: top,
                write: true,
            }];
            assert_eq!(Plot::new(Rect::EVERYTHING, &s, 0.).max, max, "{top}");
        }
    }
}
