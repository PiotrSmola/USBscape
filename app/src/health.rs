//! How a disk is doing, from the record it keeps about itself (SMART). Only an
//! administrator may read it, so a second copy of this program asks and hands
//! the answer over.
use crate::{
    art::device,
    gear::{facts, say},
    theme::*,
    widgets::*,
    window::TOP,
    *,
};
use egui::*;
use usb_core::{Attribute, Cause, Grade, Health, Kind, Port, Reason, Unit};

pub type Answer = Result<Health, Cause>;
#[derive(Default)]
pub struct State {
    chosen: String,
    /// The disk that is being asked.
    busy: Option<String>,
    /// When and what every disk answered.
    known: BTreeMap<String, (u64, Answer)>,
}
/// One disk of a device. A case for several has more of them.
#[derive(Clone)]
pub struct Disk {
    key: String,
    number: Option<u32>,
    vid: u16,
    pid: u16,
    name: String,
    note: String,
    port: String,
}

/// The work of the second copy: read one disk, give the answer back.
pub fn helper(what: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut parts = what.split(':');
    let mut next = |radix| {
        let s = parts.next().ok_or("--health DISK:VID:PID")?;
        u32::from_str_radix(s, radix).map_err(|e| e.to_string())
    };
    let (disk, vid, pid) = (next(10)?, next(16)?, next(16)?);
    let answer = usb_core::health(disk, vid as _, pid as _);
    platform::answer(&serde_json::to_vec(&answer)?)?;
    Ok(())
}
fn ask(disk: u32, vid: u16, pid: u16, consent: bool) -> Answer {
    let answer = usb_core::health(disk, vid, pid);
    if !consent || answer != Err(Cause::Rights) {
        return answer;
    }
    let reply = platform::elevated(&format!("{disk}:{vid:04x}:{pid:04x}"))?;
    serde_json::from_slice(&reply).map_err(|e| Cause::System(e.to_string()))?
}

impl Lang {
    fn grade(self, g: Grade) -> &'static str {
        match g {
            Grade::Good => self.t("good", "dobry"),
            Grade::Caution => self.t("needs attention", "wymaga uwagi"),
            Grade::Bad => self.t("failing", "psuje się"),
        }
    }
    fn reason(self, r: &Reason) -> String {
        let pl = self.0;
        let s = match r {
            Reason::Failing => self.t(
                "The disk itself expects to fail soon.",
                "Dysk sam przewiduje swoją awarię.",
            ),
            Reason::Spare => self.t(
                "The spare blocks are nearly used up.",
                "Kończą się bloki zapasowe.",
            ),
            Reason::ReadOnly => self.t(
                "The disk no longer accepts new data.",
                "Dysk nie przyjmuje już nowych danych.",
            ),
            Reason::Unreliable => self.t(
                "Errors inside the disk have made it unreliable.",
                "Przez błędy w środku nie można już na nim polegać.",
            ),
            Reason::Worn(0) => self.t(
                "Its planned life is used up.",
                "Przewidziana żywotność już się skończyła.",
            ),
            Reason::Below(id) => {
                let name = usb_core::attribute(*id, false)[usize::from(pl)];
                return match pl {
                    true => format!("„{name}” spadło do granicy ustalonej przez producenta."),
                    false => format!("“{name}” is down to the limit set by the maker."),
                };
            }
            Reason::Worn(n) => {
                return match pl {
                    true => format!("Zostało {n}% przewidzianej żywotności."),
                    false => format!("{n}% of its planned life is left."),
                };
            }
            Reason::Moved(n) => {
                return match pl {
                    true => format!("Uszkodzone sektory zastąpione zapasowymi: {n}."),
                    false => format!("Bad sectors replaced by spare ones: {n}."),
                };
            }
            Reason::Pending(n) => {
                return match pl {
                    true => format!("Sektory, które trudno odczytać: {n}."),
                    false => format!("Sectors that are hard to read: {n}."),
                };
            }
            Reason::Unreadable(n) => {
                return match pl {
                    true => format!("Sektory nie do odczytania: {n}."),
                    false => format!("Sectors that cannot be read: {n}."),
                };
            }
            Reason::Hot(t) => {
                return match pl {
                    true => format!("Jest za gorący: {t} °C."),
                    false => format!("It is too hot: {t} °C."),
                };
            }
        };
        s.into()
    }
}
/// What an answer means, in the words of a headline.
pub fn verdict(answer: &Answer, name: &str, l: Lang) -> bench::Verdict {
    let h = match answer {
        Ok(h) => h,
        Err(e) => return refusal(e, name, l),
    };
    let reasons = h.reasons();
    let worst = reasons.first().map(|r| l.reason(r));
    let (word, line, why) = match h.grade() {
        Grade::Good => (
            l.t("Healthy.", "Zdrowy."),
            match l.0 {
                true => format!("{name} nie zgłasza żadnych problemów."),
                false => format!("{name} reports no problems."),
            },
            match (h.life, h.solid()) {
                _ if h.attributes.is_empty() => l.t(
                    "The system passes on only this one answer, without temperature or wear.",
                    "System przekazuje tylko tę jedną odpowiedź, bez temperatury i zużycia.",
                ),
                (Some(_), _) => l.t(
                    "The wear is far from its end and there are no warnings.",
                    "Zużycie jest dalekie od końca i nie ma żadnych ostrzeżeń.",
                ),
                (_, false) => l.t(
                    "No sector had to be replaced and none is hard to read.",
                    "Żadnego sektora nie trzeba było zastąpić i żaden nie sprawia kłopotów.",
                ),
                _ => l.t(
                    "All values are above the limits set by the maker.",
                    "Wszystkie wartości są powyżej granic ustalonych przez producenta.",
                ),
            }
            .to_owned(),
        ),
        Grade::Caution => (
            l.t("Watch it.", "Miej go na oku."),
            worst.unwrap_or_default(),
            match reasons.first() {
                Some(Reason::Hot(_)) => l.t(
                    "Let it cool down, or give it more air. Heat makes disks slower and shortens their life.",
                    "Daj mu ostygnąć albo zapewnij przewiew. Ciepło spowalnia dysk i skraca jego życie.",
                ),
                _ => l.t(
                    "It still works. Keep a copy of important files and look here again in a few weeks: growing numbers are a bad sign.",
                    "Nadal działa. Trzymaj kopię ważnych plików i zajrzyj tu znowu za kilka tygodni: rosnące liczby to zły znak.",
                ),
            }
            .to_owned(),
        ),
        Grade::Bad => (
            l.t("Copy your files.", "Skopiuj pliki."),
            worst.unwrap_or_default(),
            l.t(
                "Move everything important off this disk now and replace it.",
                "Przenieś teraz wszystko, co ważne, i wymień ten dysk.",
            )
            .to_owned(),
        ),
    };
    bench::Verdict {
        word: word.into(),
        line,
        why,
        alone: false,
    }
}
fn refusal(e: &Cause, name: &str, l: Lang) -> bench::Verdict {
    let (word, why) = match e {
        Cause::Stick => (
            l.t("No such record.", "Bez takiego dziennika."),
            l.t(
                "Sticks and memory cards do not record their condition. A test of the real capacity writes to all of the free space and checks whether everything comes back.",
                "Pendrive'y i karty pamięci nie zapisują swojego stanu. Test prawdziwej pojemności zapisze całe wolne miejsce i sprawdzi, czy wszystko wraca bez zmian.",
            ),
        ),
        Cause::Rights => (
            l.t("Ask the disk.", "Zapytaj dysk."),
            if cfg!(windows) {
                l.t(
                    "Disks record their temperature, hours of work, wear and bad sectors (SMART). Windows shows that only to administrators, so it will ask for your consent. Reading changes nothing on the disk.",
                    "Dysk zapisuje swoją temperaturę, godziny pracy, zużycie i uszkodzone sektory (SMART). Windows pokazuje to tylko administratorowi, więc zapyta o zgodę. Odczyt niczego na dysku nie zmienia.",
                )
            } else {
                l.t(
                    "Disks record their temperature, hours of work, wear and bad sectors (SMART). Only an administrator may read that, so the system will ask for a password. Reading changes nothing on the disk.",
                    "Dysk zapisuje swoją temperaturę, godziny pracy, zużycie i uszkodzone sektory (SMART). Może to odczytać tylko administrator, więc system zapyta o hasło. Odczyt niczego na dysku nie zmienia.",
                )
            },
        ),
        Cause::Refused => (
            l.t("No consent.", "Brak zgody."),
            l.t(
                "Without an administrator the system does not show the condition of disks.",
                "Bez administratora system nie pokazuje stanu dysków.",
            ),
        ),
        Cause::Silent if cfg!(target_os = "macos") => (
            l.t("Not on a Mac.", "Nie na Macu."),
            l.t(
                "macOS does not pass the question on to USB disks. Windows and Linux can read this disk.",
                "macOS nie przekazuje takiego pytania dyskom na USB. Ten dysk odczyta Windows i Linux.",
            ),
        ),
        Cause::Silent => (
            l.t("No answer.", "Bez odpowiedzi."),
            l.t(
                "The chip between USB and the disk does not pass the question on. In another case, or directly in a computer, the disk will answer.",
                "Układ między USB a dyskiem nie przekazuje pytania. W innej obudowie albo podłączony wprost do komputera dysk odpowie.",
            ),
        ),
        Cause::Off => (
            l.t("Turned off.", "Wyłączony."),
            l.t(
                "This disk can keep a record of its condition, but somebody turned that off. This program only reads, so it leaves the setting alone.",
                "Ten dysk potrafi zapisywać swój stan, ale ktoś to wyłączył. Program tylko czyta, więc zostawia to ustawienie w spokoju.",
            ),
        ),
        Cause::Gone => (
            l.t("Gone.", "Zniknął."),
            l.t(
                "The disk was unplugged during the reading.",
                "Dysk został odłączony w czasie odczytu.",
            ),
        ),
        Cause::System(_) => (
            l.t("That did not work.", "Nie udało się."),
            l.t(
                "The system refused to read the disk.",
                "System nie pozwolił odczytać dysku.",
            ),
        ),
    };
    let mut why = why.to_owned();
    if let Cause::System(s) = e {
        why += &format!(" {s}")
    }
    bench::Verdict {
        line: name.into(),
        ..say(word, why)
    }
}
/// What an attribute counts, in a form that a person can use.
fn counted(a: &Attribute, h: &Health, l: Lang) -> String {
    match h.measure(a) {
        (n, Unit::Count) => l.thousands(n),
        (n, Unit::Percent) => format!("{n}%"),
        (n, Unit::Celsius) => format!("{n} °C"),
        (n, Unit::Minutes) => format!("{} min", l.thousands(n)),
        (n, Unit::Bytes) => l.size(n),
    }
}
impl App {
    fn health_disks(&self) -> Vec<Disk> {
        let l = self.lang;
        let mut all = Vec::new();
        for p in self.snap.ports() {
            let Some(d) = p.device.as_ref().filter(|d| d.hub.is_none()) else {
                continue;
            };
            let mut numbers = d.id.disks.clone();
            numbers.sort_unstable();
            numbers.dedup();
            let mut add = |number: Option<u32>, note: String| {
                all.push(Disk {
                    key: format!("{}#{}", d.key(), number.unwrap_or_default()),
                    number,
                    vid: d.vid,
                    pid: d.pid,
                    name: d.id.name.clone(),
                    note,
                    port: p.key.clone(),
                })
            };
            if d.kind() == Kind::Card {
                add(None, l.link(d).into());
                continue;
            }
            for n in numbers {
                let on = || d.id.volumes.iter().filter(|v| v.disk == n);
                let drives: Vec<_> = on().map(|v| v.drive.as_str()).collect();
                let note = match on().map(|v| v.total).sum() {
                    0 => String::new(),
                    size => format!("{}  {}", drives.join(", "), l.size(size)),
                };
                add(Some(n), note)
            }
        }
        all
    }
    /// What the disk of a device last said, for the pane on the map.
    pub fn health_note(&self, port: &Port) -> Option<(String, Color32)> {
        let mut disks = self.health_disks().into_iter();
        let d = disks.find(|d| d.port == port.key && d.number.is_some())?;
        let l = self.lang;
        Some(match self.health.known.get(&d.key) {
            Some((_, Ok(h))) => {
                let life = h.life.map_or(String::new(), |n| format!(", {n}%"));
                let good = h.grade() == Grade::Good;
                let c = if good { self.pal.good } else { self.pal.warn };
                (format!("{}{life}", l.grade(h.grade())), c)
            }
            Some((_, Err(Cause::Stick))) => return None,
            _ => (l.t("Check", "Sprawdź").into(), self.pal.ink),
        })
    }
    #[cfg(test)]
    pub fn health_key(&self) -> String {
        self.health.chosen.clone()
    }
    pub fn open_health(&mut self, port: &str) {
        if self.bench.active.is_some() {
            let s = "A drive is being tested. Wait or stop that test first.";
            let pl = "Trwa test nośnika. Poczekaj albo najpierw go przerwij.";
            return self.say(self.lang.t(s, pl));
        }
        if let Some(d) = self.health_disks().into_iter().find(|d| d.port == port) {
            self.health.chosen = d.key
        }
        self.bench.consent = None;
        self.bench.mode = Mode::Health;
        self.open_window(Page::Bench)
    }
    pub fn health_arrived(&mut self, key: String, answer: Answer) {
        if self.health.busy.as_ref() == Some(&key) {
            self.health.busy = None
        }
        // A refusal must not wipe out what is known.
        let kept = matches!(self.health.known.get(&key), Some((_, Ok(_))));
        if !(kept && answer.is_err()) {
            self.health.known.insert(key, (storage::now(), answer));
        } else if answer == Err(Cause::Refused) {
            self.say(refusal(&Cause::Refused, "", self.lang).word)
        }
    }
    /// Without consent only what anyone may know: whether it is a stick at all.
    fn health_ask(&mut self, d: &Disk, consent: bool) {
        let Some(number) = d.number.filter(|_| !self.replay || self.demo) else {
            let cause = if d.number.is_none() {
                Cause::Stick
            } else {
                Cause::Rights
            };
            return self.health_arrived(d.key.clone(), Err(cause));
        };
        if self.health.busy.is_some() {
            return;
        }
        self.health.busy = Some(d.key.clone());
        let (mail, key, vid, pid) = (self.mail.clone(), d.key.clone(), d.vid, d.pid);
        let demo = self.demo;
        std::thread::spawn(move || {
            let answer = std::panic::catch_unwind(|| match demo {
                true => demo::health(number, consent),
                false => ask(number, vid, pid, consent),
            });
            let answer = answer.unwrap_or_else(|_| Err(Cause::System("SMART".into())));
            mail.send(Msg::Health(key, Box::new(answer)));
        });
    }
    pub fn health_options(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let snap = self.snap.clone();
        let disks = self.health_disks();
        if !disks.iter().any(|d| d.key == self.health.chosen) {
            self.health.chosen = disks.first().map(|d| d.key.clone()).unwrap_or_default()
        }
        let start = r.bottom() - 48.;
        scroll(ui, "options", r.with_max_y(start - 14.), |ui, r| {
            let p = ui.painter().clone();
            let mut y = r.top() + 15.;
            self.modes(ui, pos2(r.left(), y));
            y += 30.;
            if disks.is_empty() {
                let s = l.t(
                    "Plug in a USB disk to see how it is doing.",
                    "Podłącz dysk USB, żeby zobaczyć, w jakim jest stanie.",
                );
                y += 6.;
                y += para(&p, pos2(r.left(), y), s, 13.5, false, r.width(), pal.sub);
            }
            for d in &disks {
                let on = d.key == self.health.chosen;
                let area = rect(r.left(), y, r.width(), 54.);
                let label = area.with_min_x(area.left() + 58.);
                let (note, c) = match self.health.known.get(&d.key) {
                    Some((_, Ok(h))) => {
                        let g = h.grade();
                        let c = if g == Grade::Good { pal.good } else { pal.warn };
                        (format!("{}, {}", d.note, l.grade(g)), c)
                    }
                    _ => (d.note.clone(), pal.sub),
                };
                let id = ("disk", &d.key);
                if choice(ui, id, area, label, on, [&d.name, &note], c, pal) {
                    self.health.chosen = d.key.clone()
                }
                if let Some(d) = snap.find(&d.port).and_then(|p| p.device.as_ref()) {
                    device(&p, d, area.left_center() + vec2(36., -1.), 58.)
                }
                y += 57.;
            }
            y + 20. - r.top()
        });
        let Some(d) = disks.iter().find(|d| d.key == self.health.chosen) else {
            return;
        };
        if !self.health.known.contains_key(&d.key) {
            self.health_ask(d, false)
        }
        let button = rect(r.left(), start, r.width(), 48.);
        let known = self.health.known.get(&d.key).map(|k| &k.1);
        let stick = known == Some(&Err(Cause::Stick));
        let name = match known {
            Some(Err(Cause::Stick)) => l.t("Test the real capacity", "Zbadaj prawdziwą pojemność"),
            Some(Err(Cause::Rights)) | None => l.t("Read the condition", "Odczytaj stan"),
            Some(_) => l.t("Read again", "Odczytaj ponownie"),
        };
        if self.replay && !self.demo {
            let s = l.t("Recorded data, read-only", "Zapis, tylko do odczytu");
            disabled(ui, button, s, pal)
        } else if self.health.busy.is_some() {
            disabled(ui, button, l.t("Reading…", "Odczytuję…"), pal)
        } else if primary(ui, "read", button, name, pal) {
            if stick {
                self.open_test(&d.port);
                self.bench.profile = disk_bench::Profile::Capacity
            } else {
                self.health_ask(d, true)
            }
        }
    }
    pub fn health_view(&mut self, ui: &mut Ui, r: Rect) {
        let (l, pal) = (self.lang, self.pal);
        let disks = self.health_disks();
        let d = disks.into_iter().find(|d| d.key == self.health.chosen);
        scroll(ui, "health", r, |ui, r| {
            let p = ui.painter().clone();
            let top = r.top() + TOP + 8.;
            let Some(d) = d else {
                let v = say(
                    l.t("How is your disk?", "Jak się ma twój dysk?"),
                    l.t(
                        "Plug one in. Disks in a case report temperature, wear and bad sectors.",
                        "Podłącz go. Dysk w obudowie poda temperaturę, zużycie i uszkodzone sektory.",
                    ),
                );
                return bench::headline(&p, r, top, &v, pal) - r.top();
            };
            let Some((when, answer)) = self.health.known.get(&d.key) else {
                let v = bench::Verdict {
                    line: d.name.clone(),
                    ..say(l.t("One moment.", "Chwila."), "")
                };
                return bench::headline(&p, r, top, &v, pal) - r.top();
            };
            let v = verdict(answer, &d.name, l);
            let mut y = bench::headline(&p, r, top, &v, pal) + 30.;
            if let Ok(h) = answer {
                y = findings(&p, r, y, h, l, pal);
                y = sheet(&p, r, y, h, *when, l, pal);
            }
            y - r.top()
        });
    }
}
/// The rest of the reasons, how much life is left and the main numbers.
fn findings(p: &Painter, r: Rect, mut y: f32, h: &Health, l: Lang, pal: Palette) -> f32 {
    let wide = r.width().min(760.);
    for reason in h.reasons().iter().skip(1) {
        let tall = para(
            p,
            pos2(r.left() + 16., y),
            &l.reason(reason),
            14.5,
            true,
            wide - 16.,
            pal.warn,
        );
        p.rect_filled(rect(r.left(), y, 3., tall), 1, ORANGE);
        y += tall + 14.;
    }
    if h.reasons().len() > 1 {
        y += 14.
    }
    if let Some(n) = h.life {
        let name = l.t("Life left", "Pozostała żywotność");
        text(p, pos2(r.left(), y + 8.), name, 14., true, pal.ink);
        let s = format!("{n}%");
        right(p, pos2(r.left() + wide, y + 8.), &s, 14., true, pal.ink);
        let c = if n > 10 { TEAL } else { ORANGE };
        let bar = rect(r.left(), y + 24., wide, 15.);
        vial(p, bar, f32::from(n) / 100., c, pal);
        y += 66.;
    }
    let mut all = Vec::new();
    if let Some(t) = h.temperature {
        let hot = h.reasons().iter().any(|r| matches!(r, Reason::Hot(_)));
        let c = if hot { pal.warn } else { pal.ink };
        all.push((format!("{t} °C"), l.t("temperature", "temperatura"), c));
    }
    if let Some(n) = h.hours {
        all.push((
            l.thousands(n),
            l.t("hours of work", "godzin pracy"),
            pal.ink,
        ))
    }
    if let Some(n) = h.starts {
        let name = l.t("times switched on", "włączeń");
        all.push((l.thousands(n), name, pal.ink))
    }
    if let Some(n) = h.written {
        let name = l.t("written so far", "zapisano łącznie");
        all.push((l.size(n), name, pal.ink))
    }
    if !all.is_empty() {
        let columns = if r.width() < 560. { 2 } else { 4 };
        for row in all.chunks(columns) {
            // The same columns in every row, also in one that is not full.
            let part = wide * row.len() as f32 / columns as f32;
            y = facts(p, r.with_max_x(r.left() + part), y, row, pal)
        }
        y += 22.;
    }
    y
}
/// Everything the disk keeps, line by line.
fn sheet(p: &Painter, r: Rect, mut y: f32, h: &Health, when: u64, l: Lang, pal: Palette) -> f32 {
    let area = r.with_max_x(r.left() + r.width().min(760.));
    let limits = h.attributes.iter().any(|a| a.now > 0);
    let small = area.width() < 520.;
    // Right edges of the three columns with points, before the count.
    let edges = [275., 205., 140.].map(|x| area.right() - x);
    let room = if limits && !small {
        edges[0] - area.left() - 86.
    } else {
        area.width() - 180.
    };
    if !h.attributes.is_empty() {
        let title = l.t("What the disk keeps", "Co zapisuje dysk");
        text(p, pos2(area.left(), y), title, 14., true, pal.ink);
        if limits && !small {
            let names = [
                l.t("now", "teraz"),
                l.t("worst", "najgorzej"),
                l.t("limit", "granica"),
            ];
            for (x, name) in edges.iter().zip(names) {
                right(p, pos2(*x, y), name, 12., false, pal.sub);
            }
        }
        let name = l.t("count", "licznik");
        right(p, pos2(area.right(), y), name, 12., false, pal.sub);
        y += 16.;
    }
    let bad: Vec<u8> = h
        .reasons()
        .iter()
        .filter_map(|r| match r {
            Reason::Below(id) => Some(*id),
            Reason::Moved(_) => Some(0x05),
            Reason::Pending(_) => Some(0xc5),
            Reason::Unreadable(_) => Some(0xc6),
            _ => None,
        })
        .collect();
    for a in &h.attributes {
        p.hline(area.x_range(), y, Stroke::new(1.0_f32, pal.line));
        let mid = y + 14.;
        let low = a.limit > 0 && a.now <= a.limit;
        let c = if low || bad.contains(&a.id) {
            pal.warn
        } else {
            pal.ink
        };
        let code = format!("{:02X}", a.id);
        text(p, pos2(area.left(), mid), &code, 12., false, pal.faint);
        let name = usb_core::attribute(a.id, h.nvme)[usize::from(l.0)];
        let at = pos2(area.left() + 30., mid);
        cropped(p, at, name, 13.5, room, false, c);
        if limits && !small {
            for (x, n) in edges.iter().zip([a.now, a.worst, a.limit]) {
                let c = if low { pal.warn } else { pal.sub };
                right(p, pos2(*x, mid), &n.to_string(), 13., false, c);
            }
        }
        let count = counted(a, h, l);
        right(p, pos2(area.right(), mid), &count, 13.5, false, c);
        y += 28.;
    }
    y += 22.;
    let kind = match h.turns {
        _ if h.nvme => "SSD, NVMe".to_owned(),
        Some(1) => "SSD, SATA".to_owned(),
        Some(n) => match l.0 {
            true => format!("talerzowy, {} obr./min", l.thousands(n.into())),
            false => format!("magnetic, {} rpm", l.thousands(n.into())),
        },
        None => String::new(),
    };
    let read = h.read.map(|n| l.size(n)).unwrap_or_default();
    for (name, value) in [
        (l.t("Model", "Model"), h.model.clone()),
        (l.t("Kind", "Rodzaj"), kind),
        (l.t("Serial number", "Numer seryjny"), h.serial.clone()),
        (l.t("Firmware", "Oprogramowanie dysku"), h.firmware.clone()),
        (l.t("Read so far", "Odczytano łącznie"), read),
        (l.t("Asked", "Odczyt stanu"), l.when(when)),
    ] {
        if !value.is_empty() {
            y = row(p, area, y, name, &value, pal)
        }
    }
    y + 40.
}
