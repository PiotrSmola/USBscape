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
                let keys = name.contains("keyboard") || name.contains("klawiatura");
                Some(if keys { Kind::Keyboard } else { Kind::Mouse })
            } else {
                [Kind::Mouse, Kind::Keyboard, Kind::Serial]
                    .into_iter()
                    .find(|k| found.contains(k))
            }
        })
        .unwrap_or_default()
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
        let st = device("ST-Link", &[], &["Ports · USB Serial Device (COM5)"]);
        assert_eq!(st.kind(), Kind::Serial);
        assert_eq!(st.serial_port(), Some("COM5"));
        let acm = device("Board", &[[2, 2, 1]], &["ttyACM0"]);
        assert_eq!(acm.serial_port(), Some("ttyACM0"));
        assert_eq!(device("?", &[], &["x (COM"]).kind(), Kind::Other);
    }
}
