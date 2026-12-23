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
