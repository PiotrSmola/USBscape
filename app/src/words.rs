//! Everything the app says about ports, devices and advice, in both languages.
use crate::*;
use usb_core::{Advice, Device, Hub, Kind, Port, Speed};

/// Title and text of one suggestion.
pub struct Tip {
    pub title: String,
    pub body: String,
}
/// `Intel(R) USB 3.20 eXtensible Host Controller - 1.20 (Microsoft)` becomes
/// ("Intel", "USB 3.2").
pub fn controller(name: &str) -> (String, String) {
    const MAKERS: [&str; 12] = [
        "Intel",
        "AMD",
        "ASMedia",
        "Renesas",
        "VIA",
        "Fresco",
        "Etron",
        "NVIDIA",
        "Apple",
        "Texas Instruments",
        "Qualcomm",
        "Thunderbolt",
    ];
    let maker = MAKERS
        .iter()
        .find(|m| name.to_lowercase().contains(&m.to_lowercase()))
        .map(|m| m.to_string())
        .unwrap_or_default();
    let version = name
        .split_whitespace()
        .find(|w| {
            w.len() >= 3 && w.starts_with(['2', '3', '4']) && w[1..].starts_with('.')
                || *w == "USB4"
        })
        .map(|w| match w.trim_end_matches(['0', ')']) {
            "USB4" => "USB4".into(),
            v => format!("USB {}", v.trim_end_matches('.')),
        })
        .unwrap_or_else(|| "USB".into());
    (maker, version)
}
/// For systems that name a controller only by its class.
fn chip_maker(vendor: u16) -> &'static str {
    match vendor {
        0x8086 => "Intel",
        0x1022 | 0x1002 => "AMD",
        0x1b21 => "ASMedia",
        0x1912 => "Renesas",
        0x1106 => "VIA",
        0x1b73 => "Fresco",
        0x1b6f => "Etron",
        0x10de => "NVIDIA",
        0x104c => "Texas Instruments",
        0x17cb => "Qualcomm",
        _ => "",
    }
}
impl Lang {
    /// The switch for starting without being asked. Tests expect one name.
    pub fn starts(self) -> &'static str {
        if cfg!(any(windows, test)) {
            self.t("Start with Windows", "Uruchamiaj z systemem")
        } else {
            self.t("Start with the system", "Uruchamiaj z systemem")
        }
    }
    /// The button of a notification.
    pub fn offer(self, test: bool) -> &'static str {
        match test {
            true => self.t("Test speed", "Testuj prędkość"),
            false => self.t("Show on map", "Pokaż na mapie"),
        }
    }
    /// At most `digits` decimals, without trailing zeros.
    fn number(self, v: f64, digits: usize) -> String {
        let s = format!("{v:.digits$}");
        let s = if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.')
        } else {
            &s
        };
        if self.0 {
            s.replace('.', ",")
        } else {
            s.into()
        }
    }
    pub fn size(self, b: u64) -> String {
        let (v, digits, unit) = match b as f64 {
            b if b < 1e9 => (b / 1e6, 0, "MB"),
            b if b < 1e11 => (b / 1e9, 1, "GB"),
            b if b < 1e12 => (b / 1e9, 0, "GB"),
            b => (b / 1e12, 2, "TB"),
        };
        format!("{} {unit}", self.number(v, digits))
    }
    /// All digits, in groups of three.
    pub fn thousands(self, n: u64) -> String {
        let (s, gap) = (n.to_string(), if self.0 { '\u{a0}' } else { ',' });
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(gap)
            }
            out.push(c)
        }
        out
    }
    /// Whole numbers above 100, one decimal below.
    pub fn rate(self, mbs: f64) -> String {
        self.number(mbs, usize::from(mbs < 100.))
    }
    pub fn plural(self, n: usize, en: [&str; 2], pl: [&str; 3]) -> String {
        let word = if !self.0 {
            en[usize::from(n != 1)]
        } else if n == 1 {
            pl[0]
        } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
            pl[1]
        } else {
            pl[2]
        };
        format!("{n} {word}")
    }
    pub fn when(self, t: u64) -> String {
        use chrono::{Local, TimeZone};
        let Some(d) = Local.timestamp_millis_opt(t as i64).single() else {
            return String::new();
        };
        let days = (Local::now().date_naive() - d.date_naive()).num_days();
        let time = d.format("%H:%M");
        match days {
            0 => format!("{} {time}", self.t("today", "dziś")),
            1 => format!("{} {time}", self.t("yesterday", "wczoraj")),
            _ => d.format("%d.%m.%Y %H:%M").to_string(),
        }
    }
    pub fn profile(self, p: Profile) -> &'static str {
        match p {
            Profile::Quick => self.t("Quick", "Szybki"),
            Profile::Standard => self.t("Standard", "Standardowy"),
            Profile::Endurance => self.t("Endurance", "Wytrzymałość"),
            Profile::Capacity => self.t("Real capacity", "Prawdziwa pojemność"),
            #[cfg(windows)]
            Profile::RawRead => self.t("Raw read", "Odczyt surowy"),
        }
    }
    pub fn kind(self, k: Kind) -> &'static str {
        match k {
            Kind::Hub => "hub",
            Kind::Storage => self.t("storage", "nośnik"),
            Kind::Mouse => self.t("mouse", "mysz"),
            Kind::Keyboard => self.t("keyboard", "klawiatura"),
            Kind::Gamepad => self.t("gamepad", "pad"),
            Kind::Camera => self.t("camera", "kamera"),
            Kind::Capture => self.t("video capture", "przechwytywanie obrazu"),
            Kind::Audio => self.t("audio", "dźwięk"),
            Kind::Microphone => self.t("microphone", "mikrofon"),
            Kind::Speaker => self.t("speakers", "głośniki"),
            Kind::SoundCard => self.t("sound card", "karta dźwiękowa"),
            Kind::Instrument => self.t("instrument, MIDI", "instrument, MIDI"),
            Kind::Network => self.t("network card", "karta sieciowa"),
            Kind::Wifi => self.t("Wi-Fi card", "karta Wi-Fi"),
            Kind::Bluetooth => "Bluetooth",
            Kind::Serial => self.t("serial port", "port szeregowy"),
            Kind::Phone => self.t("phone", "telefon"),
            Kind::Printer => self.t("printer", "drukarka"),
            Kind::Scanner => self.t("scanner", "skaner"),
            Kind::Tablet => self.t("graphics tablet", "tablet graficzny"),
            Kind::Display => self.t("display", "monitor"),
            Kind::Key => self.t("security key", "klucz bezpieczeństwa"),
            Kind::Lights => self.t("lights and fans", "podświetlenie i wentylatory"),
            Kind::Reader => self.t("card reader", "czytnik kart"),
            Kind::Card => self.t("memory card", "karta pamięci"),
            Kind::Other => self.t("device", "urządzenie"),
        }
    }
    /// The speed of a link, or the kind of a card that has none.
    pub fn link(self, d: &Device) -> &str {
        match &d.id.card {
            Some(c) if d.speed == Speed::Unknown => &c.kind,
            _ if d.empty() && d.kind() == Kind::Reader => self.t("no card", "brak karty"),
            _ => d.speed.label(),
        }
    }
    /// What to say about the current of a device. The number comes from its USB
    /// description and nobody measures it. A phone charges with far more.
    pub fn current(self, k: Kind, ma: u16) -> (&'static str, String) {
        if k == Kind::Phone {
            let unknown = self.t("not measured", "brak pomiaru");
            return (self.t("Charging", "Ładowanie"), unknown.into());
        }
        let most = self.t("up to", "do");
        let name = self.t("Declared draw", "Deklarowany pobór");
        (name, format!("{most} {ma} mA"))
    }
    pub fn failure(self, e: &Failure) -> &'static str {
        match e {
            Failure::Cancelled => self.t("Test cancelled.", "Test przerwany."),
            Failure::System => self.t(
                "System drives are excluded from tests.",
                "Dyski systemowe są wykluczone z testów.",
            ),
            Failure::Changed => self.t(
                "The drive changed or was removed. Select it again.",
                "Nośnik się zmienił albo zniknął. Wybierz go ponownie.",
            ),
            Failure::Space => self.t(
                "Not enough free space for this test. Free some up or pick a shorter one.",
                "Za mało wolnego miejsca na ten test. Zwolnij miejsce lub wybierz krótszy.",
            ),
            Failure::Unsupported => self.t(
                "This sector size or file system is not supported.",
                "Ten rozmiar sektora lub system plików nie jest obsługiwany.",
            ),
            Failure::Corrupt(_) => self.t(
                "Data read back differs from what was written. Copy your files off this drive.",
                "Odczytane dane różnią się od zapisanych. Skopiuj pliki z tego nośnika.",
            ),
            Failure::Io(_) => self.t(
                "Reading or writing failed. Check the connection and access rights.",
                "Odczyt lub zapis się nie udał. Sprawdź połączenie i uprawnienia.",
            ),
        }
    }
}
impl App {
    fn port_word(&self, p: &Port, usb: &str, plain: &str) -> String {
        let kind = match (p.usb4, p.type_c) {
            _ if p.slot() => self.lang.t("Slot", "Slot").into(),
            (true, _) => usb.replace("USB-C", "USB4"),
            (_, true) => usb.into(),
            _ => plain.to_owned(),
        };
        let mut s = format!("{kind} {}", p.number);
        if let Some(l) = self.labels.get(&p.key).filter(|l| !l.name.is_empty()) {
            s += &format!(", {}", l.name);
        }
        s
    }
    /// How to draw a socket. Some boards do not report USB-C, then the name a
    /// person gave the port counts.
    pub fn form(&self, p: &Port) -> crate::art::Form {
        use crate::art::Form;
        let named = |l: &storage::Label| {
            let name = l.name.to_lowercase().replace(['-', ' '], "");
            ["usbc", "typec", "typc"].iter().any(|w| name.contains(w))
        };
        match p.type_c || self.labels.get(&p.key).is_some_and(named) {
            _ if p.slot() => Form::Slot,
            true => Form::C,
            false => Form::A,
        }
    }
    pub fn port_name(&self, p: &Port) -> String {
        self.port_word(p, "USB-C", "Port")
    }
    /// The port inside a sentence, for example "to port 5".
    fn port_in(&self, p: &Port) -> String {
        let l = self.lang;
        self.port_word(p, l.t("USB-C port", "portu USB-C"), l.t("port", "portu"))
    }
    /// Label of a port known only by key, for history rows.
    pub fn place(&self, key: &str) -> String {
        if let Some(p) = self.snap.find(key) {
            return self.port_name(p);
        }
        if let Some(l) = self.labels.get(key).filter(|l| !l.name.is_empty()) {
            return l.name.clone();
        }
        let digits: String = key
            .chars()
            .rev()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        match digits.chars().rev().collect::<String>() {
            n if n.is_empty() => key.into(),
            n => format!("Port {n}"),
        }
    }
    pub fn device_at(&self, key: &str) -> String {
        self.snap
            .find(key)
            .and_then(|p| p.device.as_ref())
            .map(|d| d.id.name.clone())
            .unwrap_or_default()
    }
    /// One line and an explanation for the inspector.
    pub fn verdict(&self, p: &Port, d: &Device) -> Tip {
        let l = self.lang;
        if d.failed() {
            let problem = d.id.problem;
            let body = match problem {
                0 => l.t(
                    "The hub could not start this device. Plug it in again or try another port.",
                    "Hub nie uruchomił tego urządzenia. Wepnij je ponownie albo użyj innego portu.",
                ),
                10 => l.t(
                    "The driver cannot start the device (code 10).",
                    "Sterownik nie może uruchomić urządzenia (kod 10).",
                ),
                22 => l.t(
                    "The device is disabled in Device Manager (code 22).",
                    "Urządzenie jest wyłączone w Menedżerze urządzeń (kod 22).",
                ),
                28 => l.t(
                    "No driver is installed (code 28).",
                    "Brakuje sterownika (kod 28).",
                ),
                43 => l.t(
                    "The device reported a failure (code 43). Often a cable or a worn connector.",
                    "Urządzenie zgłosiło awarię (kod 43). Często winny jest kabel lub złącze.",
                ),
                _ => l.t(
                    "The system reports a problem with this device.",
                    "System zgłasza problem z tym urządzeniem.",
                ),
            };
            return Tip {
                title: l.t("Does not work.", "Nie działa.").into(),
                body: body.into(),
            };
        }
        if let Some(a) = self.advice.iter().find(|a| a.subject() == p.key)
            && let Some(tip) = self.tip(a)
        {
            let title = match a {
                Advice::Power { .. } => tip.title,
                _ => l
                    .t("Slower than it can be.", "Wolniej, niż potrafi.")
                    .into(),
            };
            return Tip {
                title,
                body: tip.body,
            };
        }
        if d.empty() {
            let (title, body) = if d.kind() == Kind::Reader {
                (
                    l.t("No card inside.", "Brak karty."),
                    l.t(
                        "Put one in and it shows up here by itself.",
                        "Włóż kartę, a sama się tu pojawi.",
                    ),
                )
            } else {
                (
                    l.t("Reports no memory.", "Nie zgłasza pamięci."),
                    l.t(
                        "The computer sees the device but nothing to read in it. A card reader without a card looks like this, and so does a stick with broken memory.",
                        "Komputer widzi urządzenie, ale nic do odczytania w środku. Tak wygląda czytnik bez karty, a także pendrive z uszkodzoną pamięcią.",
                    ),
                )
            };
            return Tip {
                title: title.into(),
                body: body.into(),
            };
        }
        if d.kind() == Kind::Card {
            return Tip {
                title: l.t("The card is ready.", "Karta jest gotowa.").into(),
                body: l
                    .t(
                        "It sits in the computer's own slot, so USB does not limit it. The system does not report the speed of this slot.",
                        "Siedzi w czytniku komputera, więc USB jej nie ogranicza. System nie podaje prędkości tego czytnika.",
                    )
                    .into(),
            };
        }
        if d.speed == Speed::Unknown {
            return Tip {
                title: l.t("Connected.", "Podłączone.").into(),
                body: l
                    .t(
                        "The system does not report the link speed.",
                        "System nie podaje prędkości łącza.",
                    )
                    .into(),
            };
        }
        let speed = d.speed.label();
        if d.thunderbolt() {
            let title = l.t(
                "Connected over Thunderbolt.",
                "Połączone przez Thunderbolt.",
            );
            let slow = d.speed < Speed::Quad;
            return Tip {
                title: title.into(),
                body: match (slow, l.0) {
                    (true, true) => format!(
                        "Łącze ma {speed}. Thunderbolt 3 i nowsze potrafią 40 Gb/s. Jeśli to urządzenie też, sprawdź kabel."
                    ),
                    (true, false) => format!(
                        "The link runs at {speed}. Thunderbolt 3 and later can do 40 Gb/s. If this device can too, check the cable."
                    ),
                    (false, true) => {
                        format!("Łącze ma {speed}. Dzielą je wszystkie urządzenia za tym złączem.")
                    }
                    (false, false) => format!(
                        "The link runs at {speed}, shared by everything behind this socket."
                    ),
                },
            };
        }
        if d.hub.is_some() && d.speed < d.max_speed {
            let most = d.max_speed.label();
            return Tip {
                title: l.t("Fast enough.", "Wystarczająco szybki.").into(),
                body: if l.0 {
                    format!(
                        "Łącze ma {speed}, a hub potrafi {most}. Nic, co jest do niego podłączone, nie potrzebuje więcej."
                    )
                } else {
                    format!(
                        "The link runs at {speed}, the hub can do {most}. Nothing plugged into it needs more."
                    )
                },
            };
        }
        Tip {
            title: l
                .t("Runs at full speed.", "Działa z pełną prędkością.")
                .into(),
            body: if self.lang.0 {
                format!(
                    "Łącze ma {speed} i tyle samo potrafi urządzenie. Port i kabel niczego nie ograniczają."
                )
            } else {
                format!(
                    "The link runs at {speed}, which is all this device can do. Port and cable are not limiting it."
                )
            },
        }
    }
    pub fn tip(&self, a: &Advice) -> Option<Tip> {
        let pl = self.lang.0;
        let port = self.snap.find(a.subject())?;
        let d = port.device.as_ref()?;
        let name = &d.id.name;
        let (now, max) = (d.speed.label(), d.max_speed.label());
        let mut title = if pl {
            format!("{name} działa wolniej, niż potrafi")
        } else {
            format!("{name} is slower than it can be")
        };
        let facts = if pl {
            format!("Łącze ma {now}, a urządzenie potrafi {max}.")
        } else {
            format!("The link runs at {now}, the device can do {max}.")
        };
        let rest = match a {
            Advice::Move { to, .. } => {
                let to = self.port_in(self.snap.find(to)?);
                if pl {
                    format!("Przełóż je do {to}.")
                } else {
                    format!("Move it to {to}.")
                }
            }
            Advice::Swap { with, .. } => {
                let other = self.device_at(with);
                let at = self.port_in(self.snap.find(with)?);
                if pl {
                    format!("Zamień je miejscami z urządzeniem {other} z {at}.")
                } else {
                    format!("Swap it with {other} in {at}.")
                }
            }
            Advice::Cable { .. } => self
                .lang
                .t(
                    "The port is fast enough, so suspect the cable or adapter.",
                    "Port jest dość szybki, więc podejrzany jest kabel lub przejściówka.",
                )
                .into(),
            Advice::Unsure { .. } => self
                .lang
                .t(
                    "Check the cable first, then try another port. This computer does not report whether this one is fast.",
                    "Najpierw sprawdź kabel, potem inny port. Komputer nie podaje, czy ten jest szybki.",
                )
                .into(),
            Advice::NoFasterPort { .. } => self
                .lang
                .t(
                    "No faster free port was found.",
                    "Nie ma wolnego szybszego portu.",
                )
                .into(),
            Advice::Power {
                hub,
                to,
                used,
                budget,
                ..
            } => {
                let hub = self.device_at(hub);
                let to = to
                    .as_ref()
                    .and_then(|k| Some(self.port_in(self.snap.find(k)?)));
                title = if pl {
                    format!("{hub} ma za mało prądu")
                } else {
                    format!("{hub} is short of power")
                };
                let mut s = if pl {
                    format!("Urządzenia proszą o {used} mA, a hub bez zasilacza daje {budget} mA.")
                } else {
                    format!(
                        "Devices ask for {used} mA, a hub without a power supply gives {budget} mA."
                    )
                };
                s += &match (to, pl) {
                    (Some(to), true) => format!(" Przełóż {name} do {to}."),
                    (Some(to), false) => format!(" Move {name} to {to}."),
                    (None, true) => format!(" Odłącz {name} albo podłącz zasilacz huba."),
                    (None, false) => format!(" Unplug {name} or power the hub."),
                };
                return Some(Tip { title, body: s });
            }
        };
        Some(Tip {
            title,
            body: format!("{facts} {rest}"),
        })
    }
    /// Text of the bubble next to the socket the advice points at.
    pub fn callout(&self, a: &Advice) -> Option<Tip> {
        let l = self.lang;
        let from = self.snap.find(a.subject())?;
        let d = from.device.as_ref()?;
        let name = &d.id.name;
        Some(match a {
            Advice::Move { speed, .. } => Tip {
                title: format!("{} {name}", l.t("Move here:", "Tu przełóż:")),
                body: format!(
                    "{} {} {}",
                    speed.label(),
                    l.t("instead of", "zamiast"),
                    d.speed.label()
                ),
            },
            Advice::Swap { .. } => Tip {
                title: format!("{} {name}", l.t("Swap with:", "Zamień z:")),
                body: self.port_name(from),
            },
            Advice::Power { to: Some(_), .. } => Tip {
                title: format!("{} {name}", l.t("Move here:", "Tu przełóż:")),
                body: l.t("more power available", "tu wystarczy prądu").into(),
            },
            _ => return None,
        })
    }
    pub fn root_name(&self, h: &Hub, index: usize) -> (String, String) {
        let l = self.lang;
        if h.thunderbolt {
            return ("Thunderbolt".into(), h.name.clone());
        }
        if h.slots() {
            let title = l.t("Memory cards", "Karty pamięci");
            let note = l.t("the computer's own slot", "czytnik w komputerze");
            return (title.into(), note.into());
        }
        let maker = |h: &Hub| {
            let named = controller(&h.name).0;
            let chip = h.chip.filter(|_| named.is_empty());
            chip.map_or(named, |(vendor, _)| chip_maker(vendor).into())
        };
        let word = l.t("Controller", "Kontroler");
        let own = maker(h);
        // Which one of several from the same maker.
        let roots = self.snap.roots.iter().enumerate();
        let same: Vec<_> = roots
            .filter(|(_, r)| !r.thunderbolt && !r.slots() && maker(r) == own)
            .map(|(i, _)| i)
            .collect();
        let title = if own.is_empty() {
            format!("{word} {}", index + 1)
        } else if same.len() > 1 {
            let n = same.iter().take_while(|i| **i < index).count() + 1;
            format!("{word} {own} {n}")
        } else {
            format!("{word} {own}")
        };
        let version = match h.chip {
            Some(c) if usb_core::usb4_chip(c) => "USB4".into(),
            _ => controller(&h.name).1,
        };
        let ports = l.plural(
            h.ports.len(),
            ["port", "ports"],
            ["port", "porty", "portów"],
        );
        (title, format!("{version} · {ports}"))
    }
    /// "E:, USB-C 1" under a device name.
    pub fn whereabouts(&self, p: &Port, d: &Device) -> String {
        let mut parts: Vec<String> = d.id.volumes.iter().map(|v| v.drive.clone()).collect();
        parts.extend(d.serial_port().map(str::to_owned));
        parts.push(self.port_name(p));
        if parts.len() == 1 {
            parts.push(self.lang.kind(d.kind()).into())
        }
        parts.join("  ")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controllers_and_plurals() {
        let (m, v) = controller("Intel(R) USB 3.20 eXtensible Host Controller - 1.20 (Microsoft)");
        assert_eq!((m.as_str(), v.as_str()), ("Intel", "USB 3.2"));
        assert_eq!(
            controller("AMD USB 3.10 eXtensible Host Controller").1,
            "USB 3.1"
        );
        assert_eq!(controller("Kontroler hosta").1, "USB");
        assert_eq!(controller("USB4 Host Router").1, "USB4");
        let pl = Lang(true);
        let say = |n| pl.plural(n, ["", ""], ["port", "porty", "portów"]);
        assert_eq!([say(1), say(3), say(5)], ["1 port", "3 porty", "5 portów"]);
        assert_eq!(
            [say(12), say(22), say(0)],
            ["12 portów", "22 porty", "0 portów"]
        );
    }
    #[test]
    fn declared_current_is_no_measurement() {
        let (en, pl) = (Lang(false), Lang(true));
        assert_eq!(en.current(Kind::Mouse, 100).1, "up to 100 mA");
        assert_eq!(pl.current(Kind::Storage, 896).1, "do 896 mA");
        assert!(!pl.current(Kind::Phone, 500).1.contains("500"));
    }
    #[test]
    fn sizes() {
        let (en, pl) = (Lang(false), Lang(true));
        assert_eq!(en.size(268_000_000), "268 MB");
        assert_eq!(en.size(64_000_000_000), "64 GB");
        assert_eq!(pl.size(37_600_000_000), "37,6 GB");
        assert_eq!(en.size(1_000_000_000_000), "1 TB");
        assert_eq!(pl.size(1_920_000_000_000), "1,92 TB");
        assert_eq!(
            (pl.rate(38.43), en.rate(1012.4)),
            ("38,4".into(), "1012".into())
        );
        assert_eq!(en.rate(100.), "100");
        assert_eq!(en.thousands(412_000_000_512), "412,000,000,512");
        assert_eq!(pl.thousands(1_000), "1\u{a0}000");
        assert_eq!(pl.thousands(999), "999");
    }
}
