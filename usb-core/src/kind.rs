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
    Audio,
    Microphone,
    Network,
    Bluetooth,
    Serial,
    Phone,
    Printer,
    #[default]
    Other,
}
impl Device {
    pub fn kind(&self) -> Kind {
        if self.hub.is_some() || self.class == 9 || self.thunderbolt() {
            return Kind::Hub;
        }
        if self.disk() {
            return Kind::Storage;
        }
        let mut found = Vec::new();
        for &[class, sub, proto] in &self.id.codes {
            found.extend(match (class, sub, proto) {
                (3, _, 1) => Some(Kind::Keyboard),
                (3, _, 2) => Some(Kind::Mouse),
                (8, ..) => Some(Kind::Storage),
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
        // Windows: "Setup class · friendly name" for every child devnode.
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
                "xnacomposite" | "xboxcomposite" => Some(Kind::Gamepad),
                _ => None,
            });
        }
        let name = self.id.name.to_lowercase();
        if self.serial_port().is_some() {
            found.push(Kind::Serial);
        }
        if ["gamepad", "controller", "joystick", "dualsense"]
            .iter()
            .any(|w| name.contains(w))
        {
            return Kind::Gamepad;
        }
        // A webcam also has a microphone and a wireless receiver exposes both a
        // mouse and a keyboard. The order decides which one names the device.
        [
            Kind::Storage,
            Kind::Camera,
            Kind::Phone,
            Kind::Printer,
            Kind::Bluetooth,
            Kind::Network,
            Kind::Audio,
        ]
        .into_iter()
        .find(|k| found.contains(k))
        .map(|k| match k {
            Kind::Audio if self.microphone(&name) => Kind::Microphone,
            k => k,
        })
        .or_else(|| {
            let both = found.contains(&Kind::Mouse) && found.contains(&Kind::Keyboard);
            if both {
                Some(self.input(&name))
            } else {
                [Kind::Mouse, Kind::Keyboard, Kind::Serial]
                    .into_iter()
                    .find(|k| found.contains(k))
            }
        })
        .unwrap_or_default()
    }
    /// Whether sound mostly goes into the computer. Many desktop microphones
    /// have a socket for headphones too, so their name counts first.
    fn microphone(&self, name: &str) -> bool {
        let says = |s: &str, words: &[&str]| words.iter().any(|w| s.contains(w));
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
        let word = name.split([' ', '-', '_']).any(|w| w == "mic");
        // On Windows the sound card inside carries the name of the product.
        let card = |s: &String| {
            let s = s.to_lowercase();
            s.starts_with("media · ") && says(&s, &WORDS)
        };
        let (hears, plays) = self.sound();
        word || says(name, &WORDS) || self.id.interfaces.iter().any(card) || hears && !plays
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
        assert_eq!(plain.kind(), Kind::Audio);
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
