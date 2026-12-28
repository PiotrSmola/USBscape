//! Memory cards. In a USB reader a card is just the content of a drive. A reader
//! that is part of the computer is no USB device, so its cards get a root of
//! their own, as Thunderbolt does.
use super::*;

/// Setup class that marks such a card. USB devices never have it.
pub(crate) const CLASS: &str = "Memory card";
const PATH: &str = "cards";

/// What a card says about itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// `SDHC`, `SDXC`…
    pub kind: String,
    /// The speed it is sold with, for example `V30 A2`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// Month and year it was made in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub made: String,
}
/// A card in a slot of the computer.
#[derive(Debug, Default)]
pub(crate) struct Slot {
    pub instance: String,
    pub serial: String,
    /// Number of the maker and name of the product, stored on the card.
    pub maker: Option<u8>,
    pub name: String,
    pub size: u64,
    pub card: Card,
    pub volumes: Vec<Volume>,
    pub parts: Vec<Partition>,
    pub disks: Vec<u32>,
}
impl Port {
    /// Takes a memory card instead of a plug.
    pub fn slot(&self) -> bool {
        self.hub_path == PATH
    }
}
impl Hub {
    /// The slots for memory cards of the computer itself.
    pub fn slots(&self) -> bool {
        self.path == PATH
    }
}
impl Device {
    /// Only what is inside can be taken out, the device itself stays.
    pub fn slotted(&self) -> bool {
        matches!(self.kind(), Kind::Card | Kind::Reader)
    }
    /// A drive that has nothing to read or write: a reader without a card, or
    /// a stick whose memory gave up.
    pub fn empty(&self) -> bool {
        !self.id.empty.is_empty() && self.id.volumes.is_empty() && self.id.parts.is_empty()
    }
}
impl Snapshot {
    /// Where a card can come or go without any USB event, for `media`.
    pub fn slots(&self) -> Vec<String> {
        let mut all = Vec::new();
        for d in self.ports().iter().filter_map(|p| p.device.as_ref()) {
            all.extend(d.id.empty.iter().cloned());
            if d.kind() == Kind::Reader {
                all.extend(d.id.volumes.iter().map(|v| v.drive.clone()));
            }
        }
        all
    }
}
/// In the order of the slots.
pub(crate) fn build(slots: Vec<Slot>) -> Option<Hub> {
    let ports = slots.into_iter().zip(1..).map(|(s, number)| {
        let maker = s.maker.and_then(maker).unwrap_or_default();
        let mut kind = s.card;
        if kind.kind.is_empty() {
            kind.kind = family(s.size).into()
        }
        let name = format!("{maker} {}", s.name).trim().to_owned();
        Port {
            key: format!("{PATH}#{number}"),
            number,
            hub_path: PATH.into(),
            device: Some(Device {
                id: Identity {
                    name: if name.is_empty() {
                        kind.kind.clone()
                    } else {
                        name
                    },
                    instance: s.instance,
                    manufacturer: maker.into(),
                    class: CLASS.into(),
                    facts: Some(Details {
                        manufacturer: maker.into(),
                        product: s.name,
                        serial: s.serial,
                        ..Default::default()
                    }),
                    card: Some(kind),
                    volumes: s.volumes,
                    parts: s.parts,
                    disks: s.disks,
                    ..Default::default()
                },
                status: 1,
                ..Default::default()
            }),
            ..Default::default()
        }
    });
    let ports: Vec<_> = ports.collect();
    (!ports.is_empty()).then(|| Hub {
        name: CLASS.into(),
        path: PATH.into(),
        ports,
        ..Default::default()
    })
}
/// The name that goes with a size, set by the standard.
fn family(bytes: u64) -> &'static str {
    match bytes {
        0 => "SD",
        // Two gigabytes and two terabytes are rounded up by a few makers.
        1..=2_200_000_000 => "SD",
        2_200_000_001..=34_400_000_000 => "SDHC",
        34_400_000_001..=2_200_000_000_000 => "SDXC",
        _ => "SDUC",
    }
}
/// Numbers of makers as they appear on real cards. There is no public list.
fn maker(id: u8) -> Option<&'static str> {
    Some(match id {
        0x01 => "Panasonic",
        0x02 => "Toshiba",
        0x03 => "SanDisk",
        0x1b => "Samsung",
        0x1d => "ADATA",
        0x27 => "Phison",
        0x28 => "Lexar",
        0x31 => "Silicon Power",
        0x41 => "Kingston",
        0x74 => "Transcend",
        0x76 => "Patriot",
        0x82 => "Sony",
        0x9c => "Angelbird",
        _ => return None,
    })
}
/// Maker and product from an instance such as
/// `SD\VID_03&OID_5344&PID_SU08G&REV_8.0\5&4617BC3&0&0`.
#[cfg(any(windows, test))]
pub(crate) fn printed(instance: &str) -> (Option<u8>, String) {
    let id = instance.split('\\').nth(1).unwrap_or_default();
    let part = |key: &str| id.split('&').find_map(|p| p.strip_prefix(key));
    let maker = part("VID_").and_then(|v| u8::from_str_radix(v, 16).ok());
    let name = part("PID_").unwrap_or_default().replace('_', " ");
    (maker, name.trim().into())
}
/// The speed classes in the status register of a card, 64 bytes in hex.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn classes(ssr: &str) -> String {
    let byte = |i: usize| {
        let s = ssr.get(i * 2..i * 2 + 2);
        s.and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0)
    };
    let mut all = Vec::new();
    // The video class says the same as the older ones and more.
    match (byte(15), byte(14) >> 4, byte(8)) {
        (v @ 6..=90, ..) => all.push(format!("V{v}")),
        (_, u @ 1..=3, _) => all.push(format!("U{u}")),
        (_, _, c @ 1..=3) => all.push(format!("C{}", c * 2)),
        (_, _, 4) => all.push("C10".into()),
        _ => {}
    }
    if let a @ 1..=2 = byte(21) & 15 {
        all.push(format!("A{a}"))
    }
    all.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cards_of_the_computer_get_a_root() {
        assert!(build(vec![]).is_none());
        let slot = |instance: &str, maker, name: &str, size| Slot {
            instance: instance.into(),
            maker,
            name: name.into(),
            size,
            ..Default::default()
        };
        let hub = build(vec![
            slot("b", Some(3), "SU08G", 7_948_206_080),
            slot("a", None, "", 63_864_569_856),
        ]);
        let c = Capture {
            native: vec![hub.unwrap()],
            ..Default::default()
        };
        let s = c.decode(1);
        assert!(s.roots[0].slots());
        let p = s.ports();
        assert!(p[0].slot() && p[0].key == "cards#1");
        let d = p[0].device.as_ref().unwrap();
        assert_eq!(d.id.name, "SanDisk SU08G");
        assert_eq!(d.id.card.as_ref().unwrap().kind, "SDHC");
        assert_eq!(d.kind(), Kind::Card);
        assert!(!d.limited() && !d.empty() && d.slotted());
        assert_eq!(p[1].device.as_ref().unwrap().id.name, "SDXC");
        assert!(s.slots().is_empty() && s.advice(|_| None).is_empty());
    }
    #[test]
    fn names_and_classes() {
        let old = r"SD\VID_03&OID_5344&PID_SU08G&REV_8.0\5&4617BC3&0&0";
        assert_eq!(printed(old), (Some(3), "SU08G".into()));
        let new = r"SD\DISK&GENERIC&SD16G&REV_3.0\4&1";
        assert_eq!(printed(new), (None, String::new()));
        assert_eq!(printed(""), (None, String::new()));
        let mut ssr = [0u8; 64];
        ssr[8] = 4;
        let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(classes(&hex(&ssr)), "C10");
        ssr[14] = 0x30;
        assert_eq!(classes(&hex(&ssr)), "U3");
        (ssr[15], ssr[21]) = (30, 0x02);
        assert_eq!(classes(&hex(&ssr)), "V30 A2");
        assert_eq!(classes("nonsense"), "");
    }
    #[test]
    fn a_reader_is_watched_and_a_dead_stick_is_not_one() {
        let device = |name: &str, empty: &[&str], disks: &[u32]| Device {
            class: 8,
            id: Identity {
                name: name.into(),
                empty: empty.iter().map(|s| s.to_string()).collect(),
                disks: disks.to_vec(),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(device("USB3.0 Card Reader", &[], &[1]).kind(), Kind::Reader);
        // Two drives in one device, one of them without anything inside.
        let two = device("USB Storage", &["F:"], &[1, 2]);
        assert_eq!((two.kind(), two.empty()), (Kind::Reader, true));
        let dead = device("USB DISK", &["F:"], &[1]);
        assert_eq!((dead.kind(), dead.empty()), (Kind::Storage, true));
    }
}
