//! What a device is, in terms a person would use. Derived from USB class
//! codes (Linux, macOS) or from the setup classes of child nodes (Windows).
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Hub,
    Storage,
    Mouse,
    Keyboard,
    Gamepad,
    Camera,
    /// A camera input or a screen grabber.
    Capture,
    /// Headphones, with or without a microphone.
    Audio,
    Microphone,
    Speaker,
    SoundCard,
    Instrument,
    Network,
    Wifi,
    Bluetooth,
    Serial,
    Phone,
    Printer,
    Scanner,
    Tablet,
    Display,
    /// A key for signing in.
    Key,
    /// Lights and fans inside a computer.
    Lights,
    /// For memory cards or chip cards.
    Reader,
    /// A memory card in a slot of the computer itself.
    Card,
    #[default]
    Other,
}
/// Makers with one sort of USB device only.
const MAKERS: [(u16, Kind); 7] = [
    (0x056a, Kind::Tablet),
    (0x256c, Kind::Tablet),
    (0x28bd, Kind::Tablet),
    (0x17e9, Kind::Display),
    (0x1050, Kind::Key),
    (0x534d, Kind::Capture),
    (0x345f, Kind::Capture),
];
/// Words in a name that say more than the class. Many of these devices only
/// call themselves an input device or belong to no class at all.
const NAMES: [(Kind, &[&str]); 9] = [
    (
        Kind::Key,
        &[
            "yubikey",
            "security key",
            "fido",
            "nitrokey",
            "solokey",
            "titan key",
        ],
    ),
    (
        Kind::Tablet,
        &[
            "pen tablet",
            "graphics tablet",
            "drawing tablet",
            "wacom",
            "intuos",
            "huion",
            "xp-pen",
        ],
    ),
    (Kind::Display, &["displaylink"]),
    (
        Kind::Scanner,
        &["scanner", "skaner", "scansnap", "canoscan"],
    ),
    (
        Kind::Capture,
        &["capture", "cam link", "live gamer", "easycap", "grabber"],
    ),
    (
        Kind::Instrument,
        &["midi", "launchkey", "launchpad", "minilab", "digital piano"],
    ),
    (
        Kind::Audio,
        &["headset", "headphone", "słuchawk", "earbuds"],
    ),
    (
        Kind::Lights,
        &[
            "mystic light",
            "aura led",
            "led controller",
            "rgb controller",
            "argb",
            "rgb led",
            "fan controller",
            "lighting node",
            "commander pro",
            "commander core",
            "icue link",
            "nzxt smart device",
            "uni hub",
            "uni fan",
        ],
    ),
    (
        Kind::Gamepad,
        &[
            "gamepad",
            "joystick",
            "dualsense",
            "dualshock",
            "xbox",
            "joy-con",
            "racing wheel",
            "driving force",
            "hotas",
        ],
    ),
];
/// Chips made for card readers, by vendor and product.
fn card_chip(vid: u16, pid: u16) -> bool {
    matches!(
        (vid, pid),
        (0x0bda, 0x0100..=0x01ff | 0x0301..=0x0328)
            | (0x05e3, 0x0716 | 0x0723..=0x0769)
            | (0x058f, 0x6331..=0x6377)
            | (0x14cd, 0x1212)
            | (0x2537, 0x1081)
            | (0x8564, 0x4000)
    )
}
fn says(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}
/// A short word has to stand alone.
fn word(s: &str, words: &[&str]) -> bool {
    s.split([' ', '-', '_', '(', ')'])
        .any(|w| words.contains(&w))
}
impl Device {
    /// Worked out once per scan, a picture asks for it many times.
    pub fn kind(&self) -> Kind {
        self.sort.unwrap_or_else(|| self.sorted())
    }
    pub(crate) fn sorted(&self) -> Kind {
        if self.hub.is_some() || self.class == 9 || self.thunderbolt() {
            return Kind::Hub;
        }
        if self.id.class == sd::CLASS {
            return Kind::Card;
        }
        if self.disk() {
            return match () {
                // Several drives in one device, one of them with nothing inside.
                _ if self.cards() || self.id.disks.len() > 1 && !self.id.empty.is_empty() => {
                    Kind::Reader
                }
                _ => Kind::Storage,
            };
        }
        let found = self.classes();
        let has = |k| found.contains(&k);
        let name = self.id.name.to_lowercase();
        if let Some((_, kind)) = MAKERS.iter().find(|m| m.0 == self.vid) {
            return *kind;
        }
        let named = NAMES.iter().find(|(kind, words)| {
            says(&name, words)
                && match kind {
                    // Printers scan as well, and scanners for codes type.
                    Kind::Scanner => !has(Kind::Printer) && !has(Kind::Keyboard),
                    // An adapter for the sockets of headphones.
                    Kind::Audio => !has(Kind::Storage) && !says(&name, &["adapter", "jack"]),
                    // Such words are also in the names of phones and drives.
                    _ => !has(Kind::Storage) && !has(Kind::Phone),
                }
        });
        if let Some((kind, _)) = named {
            // A desk microphone may be named after the headphones it can feed.
            return *kind;
        }
        let sort = |k| match k {
            Kind::Audio => self.sound_kind(&name),
            Kind::Network if self.wireless(&name) => Kind::Wifi,
            k => k,
        };
        // One stick is often both.
        if has(Kind::Bluetooth) && has(Kind::Network) {
            return sort(Kind::Network);
        }
        // A webcam also has a microphone and a wireless receiver exposes both a
        // mouse and a keyboard. The order decides which one names the device.
        let first = [
            Kind::Storage,
            Kind::Camera,
            Kind::Phone,
            Kind::Printer,
            Kind::Bluetooth,
            Kind::Network,
            Kind::Reader,
        ];
        if let Some(k) = first.into_iter().find(|k| has(*k)) {
            return sort(k);
        }
        // Consoles call it a controller, and so does much else.
        if has(Kind::Gamepad) || name.contains("controller") && !has(Kind::Serial) {
            return Kind::Gamepad;
        }
        if has(Kind::Audio) {
            return sort(Kind::Audio);
        }
        if has(Kind::Mouse) && has(Kind::Keyboard) {
            return self.input(&name);
        }
        [Kind::Mouse, Kind::Keyboard, Kind::Serial]
            .into_iter()
            .find(|k| has(*k))
            .unwrap_or_default()
    }
    /// What its interfaces are for.
    fn classes(&self) -> Vec<Kind> {
        let mut found = Vec::new();
        for &[class, sub, proto] in &self.id.codes {
            found.extend(match (class, sub, proto) {
                (3, _, 1) => Some(Kind::Keyboard),
                (3, _, 2) => Some(Kind::Mouse),
                (8, ..) => Some(Kind::Storage),
                (0x0b, ..) => Some(Kind::Reader),
                (0x0e, ..) => Some(Kind::Camera),
                (1, ..) => Some(Kind::Audio),
                (7, ..) => Some(Kind::Printer),
                (6, ..) => Some(Kind::Phone),
                (0xe0, 1, 1) => Some(Kind::Bluetooth),
                (0xe0, ..) | (2, 6 | 13 | 14, _) => Some(Kind::Network),
                (2, ..) | (10, ..) => Some(Kind::Serial),
                _ => None,
            });
        }
        // "Setup class · friendly name" for every child of the device node on
        // Windows, and for network cards on Linux.
        for entry in std::iter::once(&self.id.class).chain(&self.id.interfaces) {
            let class = entry.split(" · ").next().unwrap_or_default();
            found.extend(match class.to_ascii_lowercase().as_str() {
                "mouse" => Some(Kind::Mouse),
                "keyboard" => Some(Kind::Keyboard),
                "camera" | "image" => Some(Kind::Camera),
                "media" | "audioendpoint" => Some(Kind::Audio),
                "net" => Some(Kind::Network),
                "bluetooth" => Some(Kind::Bluetooth),
                "ports" => Some(Kind::Serial),
                "wpd" | "androidusbdeviceclass" => Some(Kind::Phone),
                "printer" | "printqueue" => Some(Kind::Printer),
                "smartcardreader" => Some(Kind::Reader),
                "xnacomposite" | "xboxcomposite" => Some(Kind::Gamepad),
                _ => None,
            });
        }
        if self.serial_port().is_some() {
            found.push(Kind::Serial);
        }
        found
    }
    /// Whether a drive is a slot for memory cards.
    fn cards(&self) -> bool {
        const WORDS: [&str; 14] = [
            "card reader",
            "cardreader",
            "czytnik kart",
            "sd/mmc",
            "sd card",
            "sdhc",
            "sdxc",
            "microsd",
            "micro sd",
            "sd reader",
            "multi-card",
            "multiple card",
            "compactflash",
            "massstorageclass",
        ];
        let named = |s: &String| says(&s.to_lowercase(), &WORDS);
        card_chip(self.vid, self.pid)
            || named(&self.id.name)
            || self.id.interfaces.iter().any(named)
    }
    fn wireless(&self, name: &str) -> bool {
        const WORDS: [&str; 5] = ["wireless", "wi-fi", "wifi", "wlan", "802.11"];
        let card = |s: &String| {
            let s = s.to_lowercase();
            s.starts_with("net · ") && says(&s, &WORDS)
        };
        self.id.radio || says(name, &WORDS) || self.id.interfaces.iter().any(card)
    }
    /// Sound cards, speakers and headphones look the same to a computer, so
    /// their names count first and the sockets they describe second.
    fn sound_kind(&self, name: &str) -> Kind {
        if self.microphone(name) {
            return Kind::Microphone;
        }
        // On Windows the sound card inside carries the name of the product.
        // Endpoints do not help, any output is called speakers there.
        let cards = self.id.interfaces.iter().map(|s| s.to_lowercase());
        let mut names: Vec<_> = cards.filter(|s| s.starts_with("media · ")).collect();
        names.push(name.into());
        let any = |words: &[&str]| names.iter().any(|s| says(s, words));
        if any(&["headset", "headphone", "słuchawk", "earbuds"]) && !any(&["adapter", "jack"]) {
            return Kind::Audio;
        }
        if any(&["speaker", "głośnik", "soundbar", "pebble"]) {
            return Kind::Speaker;
        }
        const CARDS: [&str; 23] = [
            "usb audio",
            "audio device",
            "audio adapter",
            "audio codec",
            "audio interface",
            "advanced audio",
            "sound device",
            "sound card",
            "sound blaster",
            "karta dźwiękowa",
            "interfejs audio",
            "headphone jack",
            "headphone adapter",
            "focusrite",
            "scarlett",
            "steinberg",
            "behringer",
            "audiobox",
            "goxlr",
            "xonar",
            "fiio",
            "mixer",
            "realtek",
        ];
        if any(&CARDS)
            || names
                .iter()
                .any(|s| word(s, &["dac", "amp", "motu", "umc204hd"]))
        {
            return Kind::SoundCard;
        }
        let config = self.id.facts.as_ref().map(|f| f.config.as_slice());
        let ends = terminals(config.unwrap_or_default());
        let (hears, plays) = self.sound();
        let worn = |t: &u16| matches!(t, 0x0302 | 0x0400..=0x04ff);
        // Sockets for cables instead of something that makes a sound itself.
        let socket = |t: &u16| matches!(t, 0x0600..=0x06ff);
        let notes = self.id.codes.iter().any(|c| c[..2] == [1, 3]);
        // Windows found a sound driver and nothing that records or plays.
        let part = |s: &str| self.id.interfaces.iter().any(|i| i.starts_with(s));
        let silent = part("MEDIA · ") && !part("AudioEndpoint · ");
        match () {
            _ if ends.iter().any(worn) => Kind::Audio,
            _ if ends.iter().any(socket) || plays && !hears => Kind::SoundCard,
            // Notes instead of sound.
            _ if !plays && !hears && (notes || silent) => Kind::Instrument,
            _ => Kind::Audio,
        }
    }
    /// Whether sound mostly goes into the computer. Many desktop microphones
    /// have a socket for headphones too, so their name counts first.
    fn microphone(&self, name: &str) -> bool {
        if says(name, &["headset", "headphone", "słuchawk", "earbuds"]) {
            return false;
        }
        const WORDS: [&str; 12] = [
            "microphone",
            "mikrofon",
            "condenser",
            "fifine",
            "quadcast",
            "solocast",
            "snowball",
            "yeti",
            "seiren",
            "wave:",
            "nt-usb",
            "at2020",
        ];
        // On Windows the sound card inside carries the name of the product.
        let card = |s: &String| {
            let s = s.to_lowercase();
            s.starts_with("media · ") && says(&s, &WORDS)
        };
        let (hears, plays) = self.sound();
        word(name, &["mic"])
            || says(name, &WORDS)
            || self.id.interfaces.iter().any(card)
            || hears && !plays
    }
    /// Whether the device records and whether it plays.
    pub fn sound(&self) -> (bool, bool) {
        let config = self.id.facts.as_ref().map(|f| f.config.as_slice());
        let (a, b) = streams(config.unwrap_or_default());
        (a || self.id.hears, b || self.id.plays)
    }
    /// Keyboards with macros are a mouse as well, and mice with extra buttons
    /// are a keyboard as well.
    fn input(&self, name: &str) -> Kind {
        let says = |words: &[&str]| words.iter().any(|w| name.contains(w));
        // HyperX calls its keyboards Alloy and leaves the word keyboard out.
        if says(&["keyboard", "klawiatura", "alloy"]) {
            return Kind::Keyboard;
        }
        // A receiver often lists the keyboard first even if it came with a mouse.
        if says(&["mouse", "mysz", "receiver", "dongle"]) {
            return Kind::Mouse;
        }
        // The first interface is what the BIOS uses, so it is the real purpose.
        let first = self.id.codes.iter().find_map(|code| match code {
            [3, _, 1] => Some(Kind::Keyboard),
            [3, _, 2] => Some(Kind::Mouse),
            _ => None,
        });
        first.unwrap_or(Kind::Mouse)
    }
    /// COM port or tty name, the thing people look for with a dev board.
    pub fn serial_port(&self) -> Option<&str> {
        self.id.interfaces.iter().find_map(|s| {
            if s.starts_with("tty") {
                return Some(s.as_str());
            }
            let at = s.rfind("(COM")? + 1;
            let end = at + s[at..].find(')')?;
            Some(&s[at..end])
        })
    }
}

/// Walks through the descriptors of a configuration with the interface that
/// each belongs to: class, subclass and protocol.
fn descriptors(config: &[u8]) -> impl Iterator<Item = ([u8; 3], &[u8])> {
    let (mut rest, mut of) = (config, [0; 3]);
    std::iter::from_fn(move || {
        let n = usize::from(*rest.first()?).max(2);
        let (one, more) = rest.split_at_checked(n)?;
        rest = more;
        if one[1] == 4 && n >= 9 {
            of = [one[5], one[6], one[7]]
        }
        Some((of, one))
    })
}
/// Sound going to and from the computer, by the direction of its endpoints.
fn streams(config: &[u8]) -> (bool, bool) {
    let mut found = (false, false);
    for (of, d) in descriptors(config) {
        // Isochronous endpoints that carry data, not feedback about the pace.
        let sound = of[..2] == [1, 2] && d[1] == 5 && d.len() >= 7;
        if sound && d[3] & 3 == 1 && (d[3] >> 4) & 3 != 1 {
            match d[2] & 0x80 {
                0 => found.1 = true,
                _ => found.0 = true,
            }
        }
    }
    found
}
/// What sound comes from or goes to, as an audio device describes it: codes such
/// as 0x0302 for headphones.
fn terminals(config: &[u8]) -> Vec<u16> {
    let of = |(of, d): ([u8; 3], &[u8])| {
        let ours = of[..2] == [1, 1] && d[1] == 0x24 && d.len() >= 6 && matches!(d[2], 2 | 3);
        ours.then(|| u16::from_le_bytes([d[4], d[5]]))
    };
    descriptors(config).filter_map(of).collect()
}
impl Details {
    /// How many reports a second a mouse (protocol 2) or keyboard (1) asks for.
    pub fn reports(&self, protocol: u8, speed: Speed) -> Option<u32> {
        let of = |(of, d): ([u8; 3], &[u8])| {
            let ours = of[0] == 3 && of[2] == protocol && d[1] == 5 && d.len() >= 7;
            (ours && d[2] & 0x80 != 0 && d[3] & 3 == 3 && d[6] > 0).then(|| d[6])
        };
        let step = descriptors(&self.config).filter_map(of).min()?;
        Some(match speed {
            Speed::Unknown => return None,
            Speed::Low | Speed::Full => 1000 / u32::from(step),
            // Powers of two of an eighth of a millisecond.
            _ => 8000 >> (step - 1).min(12),
        })
    }
}
/// Place and codes of a keyboard or mouse interface, from the instance ID and
/// the first compatible ID of its Windows device node. Other classes are left
/// to the setup classes, which say more about them.
#[cfg(any(windows, test))]
pub(crate) fn input_code(instance: &str, compatible: &str) -> Option<(u8, [u8; 3])> {
    fn hex(id: &str, key: &str) -> Option<u8> {
        id.split(['\\', '&']).find_map(|part| {
            let at = part.get(..key.len())?;
            let value = part.get(key.len()..)?;
            let same = at.eq_ignore_ascii_case(key);
            same.then(|| u8::from_str_radix(value, 16).ok())?
        })
    }
    let code = ["Class_", "SubClass_", "Prot_"].map(|key| hex(compatible, key));
    let code = [code[0]?, code[1]?, code[2]?];
    // A device with a single interface has no number in its ID.
    (code[0] == 3).then(|| (hex(instance, "MI_").unwrap_or(0), code))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn device(name: &str, codes: &[[u8; 3]], interfaces: &[&str]) -> Device {
        Device {
            id: Identity {
                name: name.into(),
                codes: codes.to_vec(),
                interfaces: interfaces.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    #[test]
    fn classify_by_codes_and_windows_classes() {
        let cam = device("HD Webcam", &[[14, 1, 0], [1, 1, 0]], &[]);
        assert_eq!(cam.kind(), Kind::Camera);
        let rx = device("USB Receiver", &[[3, 1, 1], [3, 1, 2]], &[]);
        assert_eq!(rx.kind(), Kind::Mouse);
        let kb = device(
            "Gaming Keyboard",
            &[],
            &["Keyboard · HID", "Mouse · HID-compliant mouse"],
        );
        assert_eq!(kb.kind(), Kind::Keyboard);
        // Reported by a user: a keyboard without the word in its name.
        let both = ["Mouse · HID-compliant mouse", "Keyboard · HID"];
        let named = device("HyperX Alloy Origins", &[], &both);
        assert_eq!(named.kind(), Kind::Keyboard);
        // The first interface decides for names that say nothing.
        let (keys, mouse) = ([3, 1, 1], [3, 1, 2]);
        let board = device("Huntsman Mini", &[[3, 0, 0], keys, mouse], &both);
        assert_eq!(board.kind(), Kind::Keyboard);
        let mice = device("G502 HERO", &[mouse, keys], &both);
        assert_eq!(mice.kind(), Kind::Mouse);
        assert_eq!(device("Model O", &[], &both).kind(), Kind::Mouse);
        let st = device("ST-Link", &[], &["Ports · USB Serial Device (COM5)"]);
        assert_eq!(st.kind(), Kind::Serial);
        assert_eq!(st.serial_port(), Some("COM5"));
        let acm = device("Board", &[[2, 2, 1]], &["ttyACM0"]);
        assert_eq!(acm.serial_port(), Some("ttyACM0"));
        assert_eq!(device("?", &[], &["x (COM"]).kind(), Kind::Other);
    }
    #[test]
    fn microphones_are_not_headphones() {
        let sound: &[[u8; 3]] = &[[1, 1, 0], [1, 2, 0]];
        let kind = |name, interfaces| device(name, sound, interfaces).kind();
        assert_eq!(kind("fifine Microphone", &[]), Kind::Microphone);
        assert_eq!(kind("USB Mic", &[]), Kind::Microphone);
        assert_eq!(kind("Dynamic Audio", &[]), Kind::Audio);
        let card = ["MEDIA · HyperX QuadCast S"];
        assert_eq!(kind("USB Composite Device", &card), Kind::Microphone);
        // The microphone of a headset does not make it one.
        let ends = ["MEDIA · Arctis 7", "AudioEndpoint · Mikrofon (Arctis 7)"];
        assert_eq!(kind("Arctis 7", &ends), Kind::Audio);
        assert_eq!(kind("Headset Microphone", &[]), Kind::Audio);
        let mut plain = device("USB PnP Sound Device", sound, &[]);
        plain.id.hears = true;
        assert_eq!(plain.kind(), Kind::Microphone);
        plain.id.plays = true;
        assert_eq!(plain.kind(), Kind::SoundCard);
    }
    #[test]
    fn sound_cards_speakers_and_instruments() {
        let sound: &[[u8; 3]] = &[[1, 1, 0], [1, 2, 0]];
        let of = |name, interfaces, hears, plays| {
            let mut d = device(name, sound, interfaces);
            (d.id.hears, d.id.plays) = (hears, plays);
            d.kind()
        };
        assert_eq!(of("Scarlett 2i2 USB", &[], true, true), Kind::SoundCard);
        let blaster = ["MEDIA · Sound Blaster Play! 3"];
        let name = "USB Composite Device";
        assert_eq!(of(name, &blaster, true, true), Kind::SoundCard);
        assert_eq!(of("FiiO K3", &[], false, true), Kind::SoundCard);
        assert_eq!(of("Topping DAC", &[], false, true), Kind::SoundCard);
        // Windows calls any output speakers, which proves nothing.
        let ends = ["MEDIA · Cloud II", "AudioEndpoint · Speakers (Cloud II)"];
        assert_eq!(of("Cloud II", &ends, true, true), Kind::Audio);
        let ends = ["MEDIA · Creative Pebble V3"];
        assert_eq!(of("Pebble V3", &ends, false, true), Kind::Speaker);
        assert_eq!(
            of("USB-C to 3.5mm Headphone Jack Adapter", &[], true, true),
            Kind::SoundCard
        );
        let notes = device("nanoKEY2", &[[1, 1, 0], [1, 3, 0]], &[]);
        assert_eq!(notes.kind(), Kind::Instrument);
        let keys = ["MEDIA · CASIO USB"];
        assert_eq!(of("CASIO USB", &keys, false, false), Kind::Instrument);
        // Linux and macOS can read what the device says it is connected to.
        let mut described = device("Model X", sound, &[]);
        let interface = [9, 4, 0, 0, 0, 1, 1, 0, 0];
        let end = |kind: u16| {
            let [a, b] = kind.to_le_bytes();
            [&interface[..], &[9, 0x24, 3, 2, a, b, 0, 1, 0]].concat()
        };
        for (code, kind) in [
            (0x0302, Kind::Audio),
            (0x0402, Kind::Audio),
            (0x0603, Kind::SoundCard),
        ] {
            described.id.facts = Some(Details {
                config: end(code),
                ..Default::default()
            });
            assert_eq!(described.kind(), kind);
        }
    }
    #[test]
    fn networks_with_and_without_a_cable() {
        let kind =
            |name, codes: &[[u8; 3]], interfaces: &[&str]| device(name, codes, interfaces).kind();
        let cable = ["Net · Realtek USB GbE Family Controller"];
        assert_eq!(kind("USB 10/100/1000 LAN", &[], &cable), Kind::Network);
        let air = ["Net · TP-Link Wireless USB Adapter"];
        assert_eq!(kind("802.11ac NIC", &[], &air), Kind::Wifi);
        assert_eq!(kind("USB Device", &[], &air), Kind::Wifi);
        assert_eq!(kind("Ethernet", &[[2, 13, 0]], &[]), Kind::Network);
        let both = ["Bluetooth · Realtek Bluetooth Adapter", air[0]];
        assert_eq!(kind("USB Device", &[], &both), Kind::Wifi);
        assert_eq!(
            kind("Bluetooth Radio", &[[0xe0, 1, 1]], &[]),
            Kind::Bluetooth
        );
        // On Linux the system knows that a card has a radio, not its name.
        let mut linux = device("Archer", &[[255, 255, 255]], &["Net · wlan0"]);
        linux.id.radio = true;
        assert_eq!(linux.kind(), Kind::Wifi);
        // A phone that shares its connection stays a phone.
        let phone = ["Net · Apple Mobile Device Ethernet", "WPD · Apple iPhone"];
        assert_eq!(kind("Apple iPhone", &[], &phone), Kind::Phone);
    }
    #[test]
    fn makers_and_names_of_other_devices() {
        let hid: &[[u8; 3]] = &[[3, 0, 0]];
        let kind = |name, codes: &[[u8; 3]]| device(name, codes, &[]).kind();
        assert_eq!(
            kind("YubiKey OTP+FIDO+CCID", &[[3, 1, 1], [11, 0, 0]]),
            Kind::Key
        );
        assert_eq!(kind("EMV Smartcard Reader", &[[11, 0, 0]]), Kind::Reader);
        assert_eq!(kind("CanoScan LiDE 300", &[[255, 0, 0]]), Kind::Scanner);
        let codes = kind("Barcode Scanner", &[[3, 1, 1]]);
        assert_eq!(codes, Kind::Keyboard);
        let printer = kind("Printer Scanner", &[[7, 1, 2], [255, 0, 0]]);
        assert_eq!(printer, Kind::Printer);
        assert_eq!(kind("Cam Link 4K", &[[14, 1, 0], [1, 1, 0]]), Kind::Capture);
        assert_eq!(kind("MYSTIC LIGHT", hid), Kind::Lights);
        assert_eq!(
            kind("DualSense Wireless Controller", &[[1, 1, 0], [3, 0, 0]]),
            Kind::Gamepad
        );
        assert_eq!(kind("USB Serial Controller", &[[2, 2, 1]]), Kind::Serial);
        let mut tablet = device("CTL-472", &[[3, 1, 2]], &[]);
        tablet.vid = 0x056a;
        assert_eq!(tablet.kind(), Kind::Tablet);
        let mut disk = device("Capture Drive", &[[8, 6, 80]], &[]);
        disk.class = 8;
        assert_eq!(disk.kind(), Kind::Storage);
        (disk.vid, disk.pid) = (0x05e3, 0x0749);
        assert_eq!(disk.kind(), Kind::Reader);
    }
    #[test]
    fn endpoints_tell_direction_and_pace() {
        let interface = |class, sub, proto| [9, 4, 0, 0, 1, class, sub, proto, 0];
        let end = |address, kind, step| [7, 5, address, kind, 64, 0, step];
        let join = |parts: &[&[u8]]| parts.concat();
        let microphone = join(&[&interface(1, 2, 0), &end(0x81, 5, 1)]);
        assert_eq!(streams(&microphone), (true, false));
        // The second endpoint only tells the computer to send faster or slower.
        let speakers = join(&[&interface(1, 2, 0), &end(1, 5, 1), &end(0x81, 0x11, 1)]);
        assert_eq!(streams(&speakers), (false, true));
        let mouse = Details {
            config: join(&[
                &interface(3, 1, 1),
                &end(0x82, 3, 10),
                &interface(3, 1, 2),
                &end(0x81, 3, 1),
            ]),
            ..Default::default()
        };
        assert_eq!(mouse.reports(2, Speed::Full), Some(1000));
        assert_eq!(mouse.reports(2, Speed::High), Some(8000));
        assert_eq!(mouse.reports(1, Speed::Full), Some(100));
        assert_eq!(mouse.reports(1, Speed::Unknown), None);
        for bad in [&[0u8][..], &[9, 4], &[200, 5, 1], &[2, 5]] {
            assert_eq!(streams(bad), (false, false));
        }
    }
    #[test]
    fn windows_ids_give_interface_codes() {
        let id = r"USB\VID_0951&PID_16E5&MI_02\7&1A2B3C4D&0&0002";
        let first = r"USB\COMPAT_VID_0951&Class_03&SubClass_01&Prot_02";
        assert_eq!(input_code(id, first), Some((2, [3, 1, 2])));
        let single = r"USB\VID_046D&PID_C077\5&2E1B&0&3";
        let plain = r"USB\Class_03&SubClass_01&Prot_02";
        assert_eq!(input_code(single, plain), Some((0, [3, 1, 2])));
        let whole = r"USB\DevClass_00&SubClass_00&Prot_00";
        assert_eq!(input_code(single, whole), None);
        assert_eq!(input_code(id, r"USB\Class_08&SubClass_06&Prot_50"), None);
        assert_eq!(input_code("", "żółć&Class_ż"), None);
    }
}
