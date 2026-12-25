//! Tests of drives: options on the left, a verdict in plain words on the right.
use crate::{art::*, glass::*, icons::*, theme::*, widgets::*, window::TOP, *};
use disk_bench::{Grade, MIB, Phase, Report};
use egui::*;
use usb_core::{Device, Port, Speed};

/// Chart geometry of the last frame, for the lens that rides on the curve.
#[derive(Clone)]
pub struct Plot {
    pub area: Rect,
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
    for i in 0..=2 {
        let v = plot.max * i as f32 / 2.;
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
            p.add(Shape::line(line, Stroke::new(3.0_f32, c)));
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
/// The numbers of a finished test. Each tube is as wide as the cable on the map
/// and filled as far as the drive uses the link.
pub fn metrics(p: &Painter, r: Rect, report: &Report, speed: Speed, l: Lang, pal: Palette) -> f32 {
    // Reading on the left, writing on the right, sequential first.
    let mut order: Vec<_> = report.metrics.iter().collect();
    order.sort_by_key(|m| (m.block == 4096, std::cmp::Reverse(m.queue), m.write));
    let gap = 40.;
    let w = (r.width() - gap) * 0.5;
    let best = report.metrics.iter().map(|m| m.mbs).fold(0.1, f64::max);
    let top = match speed {
        // Against each other when the link says nothing.
        Speed::Unknown => best * 1.1,
        s => s.reference_mbs(),
    };
    let mut y = r.top();
    for pair in order.chunks(2).take(2) {
        let main = pair[0].block != 4096;
        let (size, thick) = if main {
            (38., gauge(speed) + 5.)
        } else {
            (20., (gauge(speed) * 0.55).max(3.) + 4.)
        };
        for (i, m) in pair.iter().enumerate() {
            let x = r.left() + (w + gap) * i as f32;
            let mid = y + size * 0.55;
            let n = text(p, pos2(x, mid), &l.rate(m.mbs), size, true, pal.ink);
            let base = mid + size * 0.36 - 5.;
            let unit = if main { 14. } else { 12.5 };
            text(p, pos2(x + n + 7., base), "MB/s", unit, false, pal.sub);
            let name = match (main, m.write) {
                (true, false) => l.t("read", "odczyt").to_owned(),
                (true, true) => l.t("write", "zapis").to_owned(),
                (false, write) => {
                    let s = if write {
                        l.t("write, small files", "zapis małych plików")
                    } else {
                        l.t("read, small files", "odczyt małych plików")
                    };
                    format!("{s}, {} {}", l.t("queue", "kolejka"), m.queue)
                }
            };
            let used = n + 52.;
            let g = galley(p, &name, unit, main, pal.ink, w - used);
            let at = pos2(x + w - g.size().x, base - g.size().y * 0.5);
            p.galley(at, g, pal.ink);
            let bar = rect(x, y + size + 9., w, thick);
            vial(p, bar, (m.mbs / top) as f32, pal.speed(speed), pal);
        }
        y += size + thick + if main { 30. } else { 22. };
    }
    y
}
pub struct Verdict {
    pub word: String,
    pub line: String,
    pub why: String,
    /// The line says it all without the word.
    pub alone: bool,
}
pub fn verdict(t: &Record, max: Option<Speed>, l: Lang) -> Verdict {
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
    let (word, line) = match r.grade(t.speed) {
        _ if r.profile == Profile::Capacity => (
            l.t("Genuine.", "Prawdziwy."),
            if pl {
                format!("{name} naprawdę mieści {}.", l.size(r.bytes))
            } else {
                format!("{name} really holds {}.", l.size(r.bytes))
            },
        ),
        Grade::Unknown => (l.t("Done.", "Gotowe."), format!("{name}.")),
        _ if held => (
            l.t("Held back.", "Ograniczony."),
            if pl {
                format!("{name} jest na wolnym łączu {link}.")
            } else {
                format!("{name} is on a slow {link} link.")
            },
        ),
        Grade::Fast => (
            l.t("Fast.", "Szybki."),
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
    } else if t.speed == Speed::Unknown {
        l.t(
            "The system does not report how fast this connection can be, so there is no limit to compare with.",
            "System nie podaje, ile potrafi to złącze, więc nie ma do czego porównać wyniku.",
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
        alone: r.profile != Profile::Capacity && r.grade(t.speed) != Grade::Unknown,
    }
}
/// What the test means, as a sentence, and why. Returns the next y.
pub fn headline(p: &Painter, r: Rect, y: f32, v: &Verdict, pal: Palette) -> f32 {
    let say = if v.line.is_empty() || !v.alone {
        format!("{} {}", v.word, v.line)
    } else {
        v.line.clone()
    };
    let size = if r.width() < 640. { 25. } else { 30. };
    let mut job = text::LayoutJob::default();
    let format = TextFormat {
        font_id: font(size, true),
        color: pal.ink,
        extra_letter_spacing: size * -0.024,
        line_height: Some(size * 1.18),
        ..Default::default()
    };
    job.append(say.trim(), 0., format);
    job.wrap.max_width = r.width().min(780.);
    let g = p.layout_job(job);
    let y = y + g.size().y + 10.;
    p.galley(pos2(r.left(), y - g.size().y - 10.), g, pal.ink);
    let w = r.width().min(680.);
    y + para(p, pos2(r.left(), y), &v.why, 14., false, w, pal.sub)
}
impl App {
    pub fn bench_view(&mut self, ui: &mut Ui, r: Rect) {
        let snap = self.snap.clone();
        let mut volumes = snap.volumes();
        if self.bench.mode == Mode::Cable {
            // Nothing to compare in a slot without a cable.
            volumes.retain(|v| !v.0.slot())
        }
        if !volumes.iter().any(|v| v.2.guid == self.bench.target)
            && let Some(v) = volumes.first()
            && self.bench.active.is_none()
            // While cables are swapped the drive is away for a moment.
            && (self.bench.mode != Mode::Cable || self.bench.target.is_empty())
        {
            self.bench.target = v.2.guid.clone()
        }
        let wide = r.width() > 1180.;
        let pane = Rect::from_min_max(
            pos2(20., TOP),
            pos2(20. + if wide { 356. } else { 308. }, r.bottom() - 20.),
        );
        self.sheet(ui, pane);
        let left = pane.shrink2(vec2(16., 16.));
        let right = Rect::from_min_max(
            pos2(pane.right() + if wide { 72. } else { 60. }, 0.),
            pos2(r.right() - if wide { 56. } else { 26. }, r.bottom()),
        );
        self.plot = None;
        if self.bench.mode == Mode::Gear {
            self.gear_options(ui, left);
            return self.gear_view(ui, right);
        }
        if self.bench.mode == Mode::Health {
            self.health_options(ui, left);
            return self.health_view(ui, right);
        }
        self.bench_options(ui, left, &volumes);
        if self.bench.mode == Mode::Cable {
            self.cable_view(ui, right)
        } else {
            self.bench_result(ui, right, &volumes)
        }
    }
    /// What to test. Nothing changes while a test runs.
    pub fn modes(&mut self, ui: &Ui, at: Pos2) {
        let l = self.lang;
        let modes = [
            (Mode::Drive, l.t("Drives", "Nośniki")),
            (Mode::Health, l.t("Health", "Stan")),
            (Mode::Cable, l.t("Cables", "Kable")),
            (Mode::Gear, l.t("Peripherals", "Peryferia")),
        ];
        let mut mode = self.bench.mode;
        words(ui, "bench-mode", at, &mut mode, &modes, self.pal);
        if self.bench.active.is_none() {
            self.bench.mode = mode
        }
    }
    fn bench_options(&mut self, ui: &mut Ui, r: Rect, volumes: &[(&Port, &Device, &Volume)]) {
        let (l, pal) = (self.lang, self.pal);
        let running = self.bench.active.is_some();
        let start = r.bottom() - 48.;
        let list = r.with_max_y(start - 14.);
        scroll(ui, "options", list, |ui, r| {
            let p = ui.painter().clone();
            let mut y = r.top() + 15.;
            self.modes(ui, pos2(r.left(), y));
            y += 30.;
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
                let free = format!("{} {}", l.t("free", "wolne"), l.size(v.free));
                let (note, c) = if d.limited() {
                    let s = format!(
                        "{free}, {} {} {}",
                        d.speed.label(),
                        l.t("of", "z"),
                        d.max_speed.label()
                    );
                    (s, pal.warn)
                } else {
                    let s = format!("{free}, {}, {}", l.link(d), v.fs);
                    (s, pal.sub)
                };
                let name = format!("{}  {}", d.id.name, v.drive);
                let on = v.guid == self.bench.target;
                let area = rect(r.left(), y, r.width(), 64.);
                let text = area.with_min_x(area.left() + 58.);
                let text = text.with_max_y(area.bottom() - 9.);
                if choice(
                    ui,
                    ("drive", &v.guid),
                    area,
                    text,
                    on,
                    [&name, &note],
                    c,
                    pal,
                ) && !running
                {
                    self.bench.target = v.guid.clone();
                    self.bench.result = None;
                    self.bench.error = None;
                }
                device(&p, d, area.left_center() + vec2(36., -1.), 58.);
                let bar = rect(
                    text.left() + 14.,
                    area.bottom() - 13.,
                    text.width() - 28.,
                    5.,
                );
                fullness(&p, bar, [v.free, v.total], pal);
                y += 67.;
            }
            if self.bench.mode == Mode::Cable {
                y += 26.;
                y = self.cable_options(ui, r, y);
                return y - r.top();
            }
            y += 18.;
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
                let area = rect(r.left(), y, r.width(), 50.);
                let on = self.bench.profile == profile;
                let name = l.profile(profile);
                if choice(
                    ui,
                    ("profile", name),
                    area,
                    area,
                    on,
                    [name, note],
                    pal.sub,
                    pal,
                ) && !running
                {
                    self.bench.profile = profile;
                    self.bench.error = None;
                }
                y += 52.;
            }
            y += 18.;
            draw(
                &p,
                Icon::Shield,
                pos2(r.left() + 20., y + 9.),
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
                pos2(r.left() + 40., y),
                s,
                12.5,
                false,
                r.width() - 52.,
                pal.sub,
            );
            y + 20. - r.top()
        });
        let button = rect(r.left(), start, r.width(), 48.);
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
        let cables = self.bench.mode == Mode::Cable;
        let name = if cables {
            l.t("Measure this cable", "Zmierz ten kabel")
        } else if self.history.iter().any(|t| t.device == d.key()) {
            l.t("Test again", "Testuj ponownie")
        } else {
            l.t("Start test", "Rozpocznij test")
        };
        if !primary(ui, "start", r, name, pal) {
            return;
        }
        let profile = if cables {
            Profile::Quick
        } else {
            self.bench.profile
        };
        match profile.bytes(v.free) {
            _ if v.system => self.bench.error = Some(Failure::System),
            Err(e) => self.bench.error = Some(e),
            Ok(bytes) => {
                self.cable.running = cables;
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
            let mut y = self.bench_error(&p, r, r.top() + TOP + 8.);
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
                        alone: false,
                    };
                    y = headline(&p, r, y, &v, pal) + 30.;
                    let bar = rect(r.left(), y, r.width().min(480.), 44.);
                    speed_cable(&p, bar, d.speed, d.max_speed, pal);
                    y += 70.;
                }
                return y - r.top();
            };
            let device = selected.filter(|v| v.1.key() == t.device).map(|v| v.1);
            let v = verdict(&t, device.map(|d| d.max_speed), l);
            y = headline(&p, r, y, &v, pal) + 26.;
            y = metrics(&p, r.with_min_y(y), &t.result, t.speed, l, pal) + 24.;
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
                let h = (tall - y + r.top() - 176.).clamp(180., 380.);
                let area = rect(r.left(), y, r.width(), h);
                self.plot = Some(chart(&p, area, &t.result, t.speed, l, pal));
                y += h + 30.;
            } else {
                let s = format!("{}, {}", l.profile(t.result.profile), l.when(t.timestamp));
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
            &format!("{}. {line}", t.name),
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
        let bar = rect(r.left(), y, r.width(), gauge(t.speed) + 4.);
        vial(p, bar, done, pal.speed(t.speed), pal);
        y += 56.;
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
            let thick = gauge(h.speed) + 4.;
            let bar = rect(x, y + 52. - thick * 0.5, area.width(), thick);
            let part = (of(h, false) / top) as f32;
            vial(p, bar, part, pal.speed(h.speed), pal);
        }
        let note = l.t(
            "Read / write in MB/s, from your history",
            "Odczyt / zapis w MB/s, z historii testów",
        );
        text(p, pos2(r.left(), y + 76.), note, 12., false, pal.sub);
        y + 108.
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
            2,
            &[tag, Rect::from_center_size(c, Vec2::splat(radius * 2.))],
        );
        let look = Look {
            level: 2,
            ..self.look(22., 26.)
        };
        let blobs = [Blob::lens(c, radius), Blob::pane(tag, 10.)];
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
