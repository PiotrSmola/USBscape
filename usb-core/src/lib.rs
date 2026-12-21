//! Transport-independent USB topology, IOCTL decoding and capture playback.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
#[cfg(windows)]
mod ffi;
#[cfg(windows)]
pub use ffi::{capture, details, eject, volume_info, watch};
#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{capture, details, eject, volume_info, watch};

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Speed {
    #[default]
    Unknown,
    Low,
    Full,
    High,
    Super,
    Plus,
    Dual,
}
impl Speed {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "—",
            Self::Low => "1.5 Mb/s",
            Self::Full => "12 Mb/s",
            Self::High => "480 Mb/s",
            Self::Super => "5 Gb/s",
            Self::Plus => "10 Gb/s",
            Self::Dual => "20 Gb/s",
        }
    }
    pub fn reference_mbs(self) -> f64 {
        match self {
            Self::Unknown => 0.,
            Self::Low => 0.15,
            Self::Full => 1.2,
            Self::High => 40.,
            Self::Super => 450.,
            Self::Plus => 1050.,
            Self::Dual => 2050.,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Volume {
    pub drive: String,
    pub guid: String,
    pub serial: u32,
    pub disk: u32,
    pub total: u64,
    pub free: u64,
    pub fs: String,
    pub label: String,
    pub sector: u32,
    pub system: bool,
}
impl Volume {
    pub fn same_medium(&self, other: &Self) -> bool {
        !self.guid.is_empty()
            && self.guid == other.guid
            && self.disk == other.disk
            && self.serial == other.serial
            && self.total == other.total
            && self.drive == other.drive
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Identity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facts: Option<Details>,
    pub name: String,
    pub instance: String,
    pub manufacturer: String,
    pub class: String,
    pub service: String,
    pub driver: String,
    pub problem: u32,
    pub interfaces: Vec<String>,
    pub volumes: Vec<Volume>,
    pub disks: Vec<u32>,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: Identity,
    pub vid: u16,
    pub pid: u16,
    pub class: u8,
    pub speed: Speed,
    pub max_speed: Speed,
    pub status: u32,
    pub descriptor: Vec<u8>,
    pub hub: Option<Hub>,
}
impl Device {
    pub fn hardware_id(&self) -> String {
        format!("{:04X}:{:04X}", self.vid, self.pid)
    }
    pub fn key(&self) -> String {
        format!("{}:{}", self.hardware_id(), self.id.instance)
    }
    pub fn limited(&self) -> bool {
        self.speed != Speed::Unknown && self.speed < self.max_speed
    }
    pub fn failed(&self) -> bool {
        self.id.problem != 0 || self.status > 1
    }
    pub fn disk(&self) -> bool {
        !self.id.disks.is_empty() || !self.id.volumes.is_empty() || self.class == 8
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Port {
    pub key: String,
    pub number: u16,
    pub companion: Option<u16>,
    pub internal: bool,
    pub type_c: bool,
    pub usb3: bool,
    pub hub_path: String,
    pub error: Option<u32>,
    pub device: Option<Device>,
}
impl Port {
    pub fn contains_disk(&self) -> bool {
        self.device.as_ref().is_some_and(|d| {
            d.disk()
                || d.hub
                    .as_ref()
                    .is_some_and(|h| h.ports.iter().any(Self::contains_disk))
        })
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Hub {
    pub name: String,
    pub path: String,
    pub ports: Vec<Port>,
    pub bus_powered: bool,
    pub usb3: bool,
    pub error: Option<u32>,
}
impl Hub {
    pub fn budget(&self) -> u32 {
        let n = if self.bus_powered {
            1
        } else {
            self.ports.len() as u32
        };
        n * if self.usb3 { 900 } else { 500 }
    }
    fn flatten<'a>(&'a self, list: &mut Vec<&'a Port>) {
        for p in &self.ports {
            list.push(p);
            if let Some(h) = p.device.as_ref().and_then(|d| d.hub.as_ref()) {
                h.flatten(list);
            }
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub generation: u64,
    pub roots: Vec<Hub>,
    pub warnings: Vec<String>,
}
impl Snapshot {
    pub fn ports(&self) -> Vec<&Port> {
        let mut list = Vec::new();
        for r in &self.roots {
            r.flatten(&mut list)
        }
        list
    }
    pub fn find(&self, key: &str) -> Option<&Port> {
        self.ports().into_iter().find(|p| p.key == key)
    }
    pub fn volumes(&self) -> Vec<(&Port, &Device, &Volume)> {
        self.ports()
            .into_iter()
            .filter_map(|p| Some((p, p.device.as_ref()?)))
            .flat_map(|(p, d)| d.id.volumes.iter().map(move |v| (p, d, v)))
            .collect()
    }
    pub fn diff(&self, old: &Self) -> Diff {
        let devices = |s: &Self| {
            s.ports()
                .into_iter()
                .filter_map(|p| {
                    let d = p.device.as_ref()?;
                    Some((
                        p.key.clone(),
                        (
                            d.key(),
                            d.speed,
                            d.id.problem,
                            d.id.volumes
                                .iter()
                                .map(|v| v.guid.clone())
                                .collect::<Vec<_>>(),
                        ),
                    ))
                })
                .collect::<BTreeMap<_, _>>()
        };
        let (a, b) = (devices(old), devices(self));
        let mut diff = Diff::default();
        for (k, v) in &b {
            match a.get(k) {
                None => diff.added.push(k.clone()),
                Some(prev) if prev.0 != v.0 => {
                    diff.removed.push(k.clone());
                    diff.added.push(k.clone());
                }
                Some(prev) if prev != v => diff.changed.push(k.clone()),
                _ => {}
            }
        }
        diff.removed
            .extend(a.keys().filter(|k| !b.contains_key(*k)).cloned());
        diff
    }
}
#[derive(Debug, Default)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

// Keep variable-length driver output as bytes. Never cast untrusted, unaligned data
// to C references. Capture files are data only and cannot authorize device access.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Capture {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native: Vec<Hub>,
    pub roots: Vec<RawHub>,
    pub warnings: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RawHub {
    pub name: String,
    pub path: String,
    pub location: String,
    pub info: Vec<u8>,
    pub extended: Vec<u8>,
    pub ports: Vec<RawPort>,
    pub error: Option<u32>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RawPort {
    pub number: u16,
    pub connection: Vec<u8>,
    pub v2: Vec<u8>,
    pub connector: Vec<u8>,
    pub id: Identity,
    pub child: Option<RawHub>,
    pub error: Option<u32>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Details {
    pub config: Vec<u8>,
    pub serial: String,
    pub product: String,
    pub manufacturer: String,
    pub power_ma: Option<u16>,
}
pub(crate) fn word(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
pub(crate) fn dword(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
pub(crate) fn wide_string(b: &[u8]) -> String {
    String::from_utf16_lossy(
        &b.as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .take_while(|v| *v != 0)
            .collect::<Vec<_>>(),
    )
}
pub fn descriptor_string(b: &[u8]) -> Option<String> {
    let n = *b.first()? as usize;
    if n < 2 || !n.is_multiple_of(2) || b.get(1) != Some(&3) {
        return None;
    }
    Some(wide_string(b.get(2..n)?))
}
pub fn power_ma(config: &[u8], speed: Speed) -> Option<u16> {
    if config.len() < 9 || config[0] != 9 || config[1] != 2 || word(config, 2)? < 9 {
        return None;
    }
    Some(u16::from(config[8]) * if speed >= Speed::Super { 8 } else { 2 })
}
pub fn speeds(ex: u8, flags: u32, bcd: u16) -> (Speed, Speed) {
    use Speed::*;
    let actual = if flags & 4 != 0 {
        Plus
    } else if flags & 1 != 0 {
        Super
    } else {
        match ex {
            0 => Low,
            1 => Full,
            2 => High,
            3 => Super,
            4 => Plus,
            _ => Unknown,
        }
    };
    let max = if flags & 8 != 0 {
        Plus
    } else if flags & 2 != 0 || bcd >= 0x300 {
        Super
    } else {
        actual
    };
    (actual, actual.max(max))
}
fn normalized(path: &str) -> String {
    path.trim_start_matches(r"\\.\")
        .trim_start_matches(r"\\?\")
        .trim_start_matches(r"\??\")
        .to_ascii_uppercase()
}
impl RawHub {
    fn decode(&self) -> Hub {
        let mut hub = Hub {
            name: self.name.clone(),
            path: self.path.clone(),
            error: self.error,
            bus_powered: self.info.get(75) == Some(&1),
            usb3: dword(&self.extended, 0) == Some(3),
            ..Default::default()
        };
        let mut skip = HashSet::new();
        for raw in &self.ports {
            if !skip.insert(raw.number) {
                continue;
            }
            let mut active = raw;
            let mut pair = None;
            let mut canonical = raw.number;
            let companion = word(&raw.connector, 14).unwrap_or_default();
            if companion != raw.number
                && companion != 0
                && !skip.contains(&companion)
                && let Some(s) = raw.connector.get(16..)
                && normalized(&wide_string(s)) == normalized(&self.path)
                && let Some(other) = self.ports.iter().find(|p| p.number == companion)
                && (dword(&raw.connection, 31) == Some(0)
                    || dword(&other.connection, 31) == Some(0))
            {
                if dword(&other.connection, 31).unwrap_or(0) != 0 {
                    active = other
                }
                skip.insert(companion);
                canonical = raw.number.min(companion);
                pair = Some(if active.number == companion {
                    raw.number
                } else {
                    companion
                });
            }
            let props = dword(&active.connector, 8);
            let d = &active.connection;
            let status = dword(d, 31);
            let mut port = Port {
                key: format!("{}#USB({canonical})", self.location),
                number: active.number,
                companion: pair,
                internal: props.is_some_and(|f| f & 1 == 0),
                type_c: props.is_some_and(|f| f & 8 != 0),
                usb3: hub.usb3
                    || pair.is_some()
                    || dword(&active.v2, 8).unwrap_or_default() & 4 != 0,
                hub_path: self.path.clone(),
                error: active.error,
                device: None,
            };
            if let Some(code) = status {
                if code != 0 {
                    let (speed, max_speed) = if code == 1 {
                        speeds(
                            d[23],
                            dword(&active.v2, 12).unwrap_or(0),
                            word(d, 6).unwrap_or(0),
                        )
                    } else {
                        (Speed::Unknown, Speed::Unknown)
                    };
                    let mut dev = Device {
                        id: active.id.clone(),
                        vid: word(d, 12).unwrap_or(0),
                        pid: word(d, 14).unwrap_or(0),
                        class: d[8],
                        speed,
                        max_speed,
                        status: code,
                        descriptor: d[4..22].to_vec(),
                        hub: active.child.as_ref().map(Self::decode),
                    };
                    if dev.id.name.is_empty() {
                        dev.id.name = format!("USB {}", dev.hardware_id())
                    }
                    port.device = Some(dev);
                }
            } else {
                port.error.get_or_insert(13);
            }
            hub.ports.push(port);
        }
        hub.usb3 |= hub.ports.iter().any(|p| p.usb3);
        hub
    }
}
impl Capture {
    pub fn decode(&self, generation: u64) -> Snapshot {
        Snapshot {
            generation,
            roots: self
                .roots
                .iter()
                .map(RawHub::decode)
                .chain(self.native.iter().cloned())
                .collect(),
            warnings: self.warnings.clone(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_descriptors() {
        for n in 0..=255 {
            let b = vec![n; n as usize];
            let _ = descriptor_string(&b);
            let _ = power_ma(&b, Speed::High);
            RawHub {
                ports: vec![RawPort {
                    number: 1,
                    connection: b.clone(),
                    connector: b.clone(),
                    v2: b,
                    ..Default::default()
                }],
                ..Default::default()
            }
            .decode();
        }
        assert_eq!(
            descriptor_string(&[6, 3, 65, 0, 66, 0]).as_deref(),
            Some("AB")
        );
        assert_eq!(descriptor_string(&[5, 3, 65, 0, 0]), None);
        assert_eq!(
            power_ma(&[9, 2, 9, 0, 1, 1, 0, 128, 112], Speed::Plus),
            Some(896)
        );
    }
    #[test]
    fn v2_supersedes_legacy() {
        use Speed::*;
        assert_eq!(speeds(2, 15, 0x310), (Plus, Plus));
        assert_eq!(speeds(2, 2, 0x210), (High, Super));
        assert_eq!(speeds(1, 0, 0x200), (Full, Full));
    }
    #[test]
    fn companion_stable_across_speed_and_replay() {
        let mut a = RawPort {
            number: 2,
            connection: vec![0; 35],
            connector: vec![0; 16],
            ..Default::default()
        };
        a.connector[8] = 9;
        a.connector[14] = 8;
        a.connector.extend_from_slice(b"H\0");
        let mut b = RawPort {
            number: 8,
            connection: vec![0; 35],
            ..Default::default()
        };
        b.connection[31] = 1;
        b.connection[12] = 0x34;
        b.connection[13] = 0x12;
        let mut record = Capture {
            roots: vec![RawHub {
                path: "H".into(),
                location: "PCI".into(),
                ports: vec![a, b],
                ..Default::default()
            }],
            ..Default::default()
        };
        let saved = serde_json::to_string(&record).unwrap();
        let first = serde_json::from_str::<Capture>(&saved).unwrap().decode(0);
        assert_eq!(first.ports().len(), 1);
        assert_eq!(first.ports()[0].device.as_ref().unwrap().vid, 0x1234);
        record.roots[0].ports[1].connection[31] = 0;
        let second = record.decode(1);
        assert_eq!(second.diff(&first).removed, ["PCI#USB(2)"]);
        assert!(second.ports()[0].type_c);
    }
}
