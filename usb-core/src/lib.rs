//! Transport-independent USB topology, IOCTL decoding and capture playback.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
mod advice;
#[cfg(windows)]
mod ffi;
mod kind;
mod partition;
mod sd;
// macOS does not let a program talk to a USB disk like this.
#[cfg_attr(not(any(windows, target_os = "linux", test)), allow(dead_code))]
mod smart;
mod thunderbolt;
#[cfg(unix)]
mod unix;
pub use advice::Advice;
#[cfg(windows)]
pub use ffi::{
    capture, details, eject, eject_card, free_space, health, holders, media, volume_info, watch,
};
pub use kind::Kind;
pub use partition::Partition;
pub use sd::Card;
pub use smart::{Attribute, Cause, Grade, Health, Reason, Unit, attribute};
#[cfg(unix)]
pub use unix::{
    capture, details, eject, eject_card, free_space, health, holders, media, volume_info, watch,
};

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
    Quad,
    Octo,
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
            Self::Quad => "40 Gb/s",
            Self::Octo => "80 Gb/s",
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
            Self::Quad => 3800.,
            Self::Octo => 7600.,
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
    /// Class, subclass and protocol of each interface, where known.
    #[serde(default)]
    pub codes: Vec<[u8; 3]>,
    /// The name of its folder in /sys/bus/usb/devices on Linux.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub node: String,
    /// Windows made a recording or a playback device of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hears: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plays: bool,
    /// A network card without a cable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub radio: bool,
    /// Drives of this device that have no medium inside.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub empty: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    pub volumes: Vec<Volume>,
    /// The rest of the disk, which this system does not open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Partition>,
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
    /// What it is, once that is known.
    #[serde(skip)]
    pub sort: Option<Kind>,
}
impl Identity {
    /// Free and total bytes of all volumes together. Volumes that share one
    /// container report the same numbers and count once.
    pub fn space(&self) -> Option<[u64; 2]> {
        let mut all: Vec<_> = self.volumes.iter().map(|v| [v.free, v.total]).collect();
        all.sort_unstable();
        all.dedup();
        let sum = |i: usize| all.iter().map(|v| v[i]).sum::<u64>();
        Some([sum(0), sum(1)]).filter(|v| v[1] > 0)
    }
}
impl Device {
    pub fn hardware_id(&self) -> String {
        format!("{:04X}:{:04X}", self.vid, self.pid)
    }
    pub fn key(&self) -> String {
        format!("{}:{}", self.hardware_id(), self.id.instance)
    }
    /// Slower than it could be, and somebody would notice. A hub needs no faster
    /// link than the devices on it.
    pub fn limited(&self) -> bool {
        self.speed != Speed::Unknown && self.wants(self.speed)
    }
    fn wants(&self, link: Speed) -> bool {
        let inner = |h: &Hub| {
            let mut devices = h.ports.iter().filter_map(|p| p.device.as_ref());
            devices.any(|d| d.wants(link))
        };
        self.max_speed > link && self.hub.as_ref().is_none_or(inner)
    }
    pub fn failed(&self) -> bool {
        self.id.problem != 0 || self.status > 1
    }
    /// A Thunderbolt or USB4 router, for example a dock.
    pub fn thunderbolt(&self) -> bool {
        self.id.class == thunderbolt::CLASS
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
    /// Carries USB4 as well, known from the controller chip.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub usb4: bool,
    /// May be the slow half of a fast socket. The firmware did not say.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unpaired: bool,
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
    /// Sockets seen as Thunderbolt or USB4, which carry more than USB.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thunderbolt: bool,
    /// PCI vendor and device of a controller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<(u16, u16)>,
}
/// The device instance behind the path of a hub:
/// `\\.\USB#ROOT_HUB30#4&2A&0&0#{…}` is `USB\ROOT_HUB30\4&2A&0&0`.
pub fn hub_instance(path: &str) -> Option<String> {
    let name = path.trim_start_matches(['\\', '.', '?']);
    let id = name.rsplit_once("#{").map_or(name, |(id, _)| id);
    let parts: Vec<_> = id.split('#').collect();
    (parts.len() == 3 && !parts.contains(&"")).then(|| parts.join("\\"))
}
/// USB controllers inside chips made only for USB4 sockets: ASMedia ASM4242,
/// Intel Maple Ridge and Barlow Ridge. Processors with USB4 are left out, since
/// a board does not have to wire it to every socket.
pub fn usb4_chip(chip: (u16, u16)) -> bool {
    matches!(
        chip,
        (0x1b21, 0x2426) | (0x8086, 0x1135 | 0x1138 | 0x5782 | 0x5785)
    )
}
/// Vendor and device from `PCI\VEN_1B21&DEV_2426&SUBSYS_…`.
fn pci_chip(instance: &str) -> Option<(u16, u16)> {
    let id = instance.to_ascii_uppercase();
    let hex = |key: &str| {
        let at = id.find(key)? + key.len();
        u16::from_str_radix(id.get(at..at + 4)?, 16).ok()
    };
    Some((hex("VEN_")?, hex("DEV_")?))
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
    /// Ports that can be the other half of the same socket: on the same hub, not
    /// paired by the firmware, and one of the two is fast.
    pub fn halves(&self, key: &str) -> Vec<&Port> {
        let whole = |p: &Port| p.companion.is_some() || p.internal;
        let find = |h: &&Hub| h.ports.iter().any(|p| p.key == key);
        let Some(hub) = self.hubs().into_iter().find(find) else {
            return vec![];
        };
        let own = hub.ports.iter().find(|p| p.key == key);
        let Some(own) = own.filter(|p| !whole(p)) else {
            return vec![];
        };
        let other = |p: &&Port| !whole(p) && p.usb3 != own.usb3;
        hub.ports.iter().filter(other).collect()
    }
    fn hubs(&self) -> Vec<&Hub> {
        let inner = |p: &&'_ Port| p.device.as_ref().is_some_and(|d| d.hub.is_some());
        let ports = self.ports().into_iter().filter(inner);
        let inner = ports.filter_map(|p| p.device.as_ref()?.hub.as_ref());
        self.roots.iter().chain(inner).collect()
    }
    /// Make one socket of two halves that a person knows to belong together.
    /// False if they cannot be, for example with a device in each.
    pub fn unite(&mut self, one: &str, two: &str) -> bool {
        if !self.halves(one).iter().any(|p| p.key == two) {
            return false;
        }
        fn within<'a>(hub: &'a mut Hub, key: &str) -> Option<&'a mut Hub> {
            if hub.ports.iter().any(|p| p.key == key) {
                return Some(hub);
            }
            let mut inner = hub.ports.iter_mut();
            inner.find_map(|p| within(p.device.as_mut()?.hub.as_mut()?, key))
        }
        let Some(hub) = self.roots.iter_mut().find_map(|h| within(h, one)) else {
            return false;
        };
        let at = |hub: &Hub, key: &str| hub.ports.iter().position(|p| p.key == key);
        let (Some(i), Some(j)) = (at(hub, one), at(hub, two)) else {
            return false;
        };
        let (i, j) = (i.min(j), i.max(j));
        let b = hub.ports.remove(j);
        let a = hub.ports.remove(i);
        let usb4 = a.usb4 || b.usb4;
        // As with pairs from the firmware, the lower number owns the key.
        let (a, b) = if a.number < b.number { (a, b) } else { (b, a) };
        match join(a, b) {
            Ok(mut p) => {
                p.usb4 = usb4;
                p.unpaired = false;
                hub.ports.insert(i, p);
                // Without a fast half left over the other slow ports are slow.
                let alone = |p: &Port| p.companion.is_none() && !p.internal;
                if !hub.ports.iter().any(|p| p.usb3 && alone(p)) {
                    hub.ports.iter_mut().for_each(|p| p.unpaired = false)
                }
                true
            }
            Err(pair) => {
                hub.ports.insert(i, pair.0);
                hub.ports.insert(j, pair.1);
                false
            }
        }
    }
    /// Free space changes without anything being plugged in.
    pub fn set_free(&mut self, drive: &str, free: u64) {
        fn walk(h: &mut Hub, drive: &str, free: u64) {
            for d in h.ports.iter_mut().filter_map(|p| p.device.as_mut()) {
                for v in d.id.volumes.iter_mut().filter(|v| v.drive == drive) {
                    v.free = free
                }
                if let Some(h) = &mut d.hub {
                    walk(h, drive, free)
                }
            }
        }
        for h in &mut self.roots {
            walk(h, drive, free)
        }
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
    /// Device instance of a controller, empty for hubs.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instance: String,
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
    #[serde(default)]
    pub plus: Vec<u8>,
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
    /// Fastest link the device advertises in its BOS descriptor.
    #[serde(default)]
    pub max_speed: Option<Speed>,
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
/// Bits per second of one lane from a sublink speed attribute (USB 3.2, 9.6.2.5).
fn lane_rate(attr: u32) -> u64 {
    u64::from(attr >> 16) * 1000u64.pow(attr >> 4 & 3)
}
fn by_rate(bits: u64) -> Option<Speed> {
    match bits {
        20_000_000_000.. => Some(Speed::Dual),
        10_000_000_000.. => Some(Speed::Plus),
        5_000_000_000.. => Some(Speed::Super),
        _ => None,
    }
}
/// USB_NODE_CONNECTION_SUPERSPEEDPLUS_INFORMATION. Lane counts are zero-based.
fn plus_speed(b: &[u8]) -> Option<Speed> {
    let lanes = u64::from(dword(b, 12)?) + 1;
    if lanes > 2 {
        return None;
    }
    by_rate(lane_rate(dword(b, 8)?) * lanes)
}
/// Fastest SuperSpeedPlus rate in a Binary Object Store descriptor.
pub fn bos_speed(b: &[u8]) -> Option<Speed> {
    if b.get(1) != Some(&15) {
        return None;
    }
    let mut at = usize::from(*b.first()?);
    let mut best = None;
    while let Some(&n) = b.get(at).filter(|n| **n >= 3) {
        let Some(cap) = b.get(at..at + usize::from(n)) else {
            break;
        };
        let speed = match (cap[1], cap[2]) {
            // SuperSpeed USB capability, SuperSpeedPlus capability
            (16, 3) => Some(Speed::Super),
            (16, 10) => (12..cap.len())
                .step_by(4)
                .filter_map(|i| by_rate(lane_rate(dword(cap, i)?)))
                .max(),
            _ => None,
        };
        best = best.max(speed);
        at += usize::from(n);
    }
    best
}
fn normalized(path: &str) -> String {
    path.trim_start_matches(r"\\.\")
        .trim_start_matches(r"\\?\")
        .trim_start_matches(r"\??\")
        .to_ascii_uppercase()
}
/// Combine the USB 2 and USB 3 halves of one physical socket. `a` owns the key,
/// so labels survive replugging at another speed. Two unrelated devices on the
/// halves mean the pairing information is wrong; both ports are kept then.
fn join(mut a: Port, mut b: Port) -> Result<Port, Box<(Port, Port)>> {
    match (&mut a.device, &mut b.device) {
        (Some(x), Some(y)) => {
            let (Some(p), Some(q)) = (&mut x.hub, &mut y.hub) else {
                return Err(Box::new((a, b)));
            };
            // A USB 3 hub is two hubs in one case. Its sockets share numbers.
            let mut fast = std::mem::take(&mut q.ports);
            let slow = std::mem::take(&mut p.ports);
            let mut ports = Vec::new();
            for s in slow {
                match fast.iter().position(|f| f.number == s.number) {
                    Some(i) => match join(s, fast.remove(i)) {
                        Ok(p) => ports.push(p),
                        Err(pair) => ports.extend([pair.0, pair.1]),
                    },
                    None => ports.push(s),
                }
            }
            ports.extend(fast);
            let first = x.speed >= y.speed;
            let base = if first { p } else { q };
            base.ports = ports;
            base.usb3 = true;
            if !first {
                std::mem::swap(x, y);
                std::mem::swap(&mut a.number, &mut b.number);
                std::mem::swap(&mut a.hub_path, &mut b.hub_path);
            }
        }
        (None, Some(_)) => {
            std::mem::swap(&mut a.device, &mut b.device);
            std::mem::swap(&mut a.number, &mut b.number);
            std::mem::swap(&mut a.hub_path, &mut b.hub_path);
            std::mem::swap(&mut a.error, &mut b.error);
        }
        _ => {}
    }
    a.companion = Some(b.number);
    a.internal &= b.internal;
    a.type_c |= b.type_c;
    a.usb3 = true;
    Ok(a)
}
impl RawPort {
    fn decode(&self, hub: &RawHub, usb3: bool) -> Port {
        let props = dword(&self.connector, 8);
        let d = &self.connection;
        let mut port = Port {
            key: format!("{}#USB({})", hub.location, self.number),
            number: self.number,
            companion: None,
            internal: props.is_some_and(|f| f & 1 == 0),
            type_c: props.is_some_and(|f| f & 8 != 0),
            usb3: usb3 || dword(&self.v2, 8).unwrap_or_default() & 4 != 0,
            hub_path: hub.path.clone(),
            error: self.error,
            ..Default::default()
        };
        let Some(code) = dword(d, 31) else {
            port.error.get_or_insert(13);
            return port;
        };
        if code != 0 {
            let (mut speed, mut max_speed) = if code == 1 {
                speeds(
                    d[23],
                    dword(&self.v2, 12).unwrap_or(0),
                    word(d, 6).unwrap_or(0),
                )
            } else {
                (Speed::Unknown, Speed::Unknown)
            };
            if speed >= Speed::Super
                && let Some(s) = plus_speed(&self.plus)
            {
                speed = speed.max(s);
                max_speed = max_speed.max(speed);
            }
            let mut dev = Device {
                id: self.id.clone(),
                vid: word(d, 12).unwrap_or(0),
                pid: word(d, 14).unwrap_or(0),
                class: d[8],
                speed,
                max_speed,
                status: code,
                descriptor: d[4..22].to_vec(),
                hub: self.child.as_ref().map(RawHub::decode),
                sort: None,
            };
            if dev.id.name.is_empty() {
                dev.id.name = format!("USB {}", dev.hardware_id())
            }
            port.device = Some(dev);
        }
        port
    }
    fn companion(&self, hub: &RawHub) -> Option<u16> {
        let n = word(&self.connector, 14).filter(|n| *n != 0 && *n != self.number)?;
        let link = wide_string(self.connector.get(16..)?);
        (normalized(&link) == normalized(&hub.path)).then_some(n)
    }
}
impl RawHub {
    fn decode(&self) -> Hub {
        let mut hub = Hub {
            name: self.name.clone(),
            path: self.path.clone(),
            error: self.error,
            bus_powered: self.info.get(75) == Some(&1),
            usb3: dword(&self.extended, 0) == Some(3),
            chip: pci_chip(&self.instance),
            ..Default::default()
        };
        let mut seen = HashSet::new();
        let mut todo: Vec<_> = self
            .ports
            .iter()
            .filter(|p| seen.insert(p.number))
            .map(|p| (p.companion(self), p.decode(self, hub.usb3)))
            .collect();
        todo.reverse();
        while let Some((pair, port)) = todo.pop() {
            let other = pair.and_then(|n| todo.iter().position(|(_, p)| p.number == n));
            let Some(i) = other else {
                hub.ports.push(port);
                continue;
            };
            let (_, other) = todo.remove(i);
            // The lower number owns the key: it does not depend on scan order.
            let (a, b) = if port.number < other.number {
                (port, other)
            } else {
                (other, port)
            };
            match join(a, b) {
                Ok(p) => hub.ports.push(p),
                Err(pair) => hub.ports.extend([pair.0, pair.1]),
            }
        }
        hub.usb3 |= hub.ports.iter().any(|p| p.usb3);
        let usb4 = hub.chip.is_some_and(usb4_chip);
        let alone = |p: &Port| p.companion.is_none() && !p.internal;
        let half = hub.ports.iter().any(|p| p.usb3 && alone(p));
        for p in &mut hub.ports {
            p.usb4 = usb4 && p.type_c;
            p.unpaired = half && !p.usb3 && alone(p);
        }
        hub
    }
}
impl Capture {
    pub fn decode(&self, generation: u64) -> Snapshot {
        fn sort(hub: &mut Hub) {
            for d in hub.ports.iter_mut().filter_map(|p| p.device.as_mut()) {
                d.sort = Some(d.sorted());
                d.hub.iter_mut().for_each(sort);
            }
        }
        let roots = self.roots.iter().map(RawHub::decode);
        let mut roots: Vec<_> = roots.chain(self.native.iter().cloned()).collect();
        roots.iter_mut().for_each(sort);
        Snapshot {
            generation,
            roots,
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
    fn random_driver_output_never_panics() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut bytes = |max: usize| {
            let mut next = || {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x
            };
            let n = next() as usize % max;
            (0..n).map(|_| next() as u8).collect::<Vec<_>>()
        };
        for _ in 0..3000 {
            let ports = (0..4)
                .map(|_| RawPort {
                    number: bytes(9).len() as u16,
                    connection: bytes(64),
                    v2: bytes(24),
                    connector: bytes(40),
                    plus: bytes(32),
                    child: Some(RawHub {
                        info: bytes(90),
                        extended: bytes(9),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect();
            let c = Capture {
                roots: vec![RawHub {
                    ports,
                    ..Default::default()
                }],
                ..Default::default()
            };
            c.decode(1).advice(|_| Some(500));
            let mut bos = bytes(80);
            if let Some(b) = bos.get_mut(1) {
                *b = 15
            }
            let _ = bos_speed(&bos);
        }
    }
    #[test]
    fn lanes_and_bos() {
        // 10 Gb/s per lane: mantissa 10, exponent 3 (Gb/s).
        let attr = (10u32 << 16 | 1 << 14 | 3 << 4).to_le_bytes();
        let info = |lanes: u32| {
            let mut b = vec![0; 24];
            b[8..12].copy_from_slice(&attr);
            b[12..16].copy_from_slice(&lanes.to_le_bytes());
            b
        };
        assert_eq!(plus_speed(&info(0)), Some(Speed::Plus));
        assert_eq!(plus_speed(&info(1)), Some(Speed::Dual));
        assert_eq!(plus_speed(&info(77)), None);
        assert_eq!(plus_speed(&[]), None);
        let mut bos = vec![5, 15, 0, 0, 2];
        bos.extend([10, 16, 3, 0, 14, 0, 1, 10, 255, 7]);
        assert_eq!(bos_speed(&bos), Some(Speed::Super));
        bos.extend([20, 16, 10, 0, 1, 0, 0, 0, 0, 17, 0, 0]);
        bos.extend(attr);
        bos.extend(attr);
        assert_eq!(bos_speed(&bos), Some(Speed::Plus));
    }
    #[test]
    fn both_halves_of_a_usb3_hub_are_one_device() {
        let port = |key: &str, number, device| Port {
            key: key.into(),
            number,
            hub_path: key.into(),
            device,
            ..Default::default()
        };
        let hub = |speed, ports| {
            Some(Device {
                speed,
                hub: Some(Hub {
                    ports,
                    ..Default::default()
                }),
                ..Default::default()
            })
        };
        let dev = |vid| {
            Some(Device {
                vid,
                ..Default::default()
            })
        };
        let slow = hub(
            Speed::High,
            vec![port("2-1", 1, dev(1)), port("2-2", 2, None)],
        );
        let fast = hub(
            Speed::Super,
            vec![port("9-1", 1, None), port("9-2", 2, dev(2))],
        );
        let p = join(port("2", 2, slow), port("9", 9, fast)).unwrap();
        assert_eq!((p.key.as_str(), p.number, p.companion), ("2", 9, Some(2)));
        let d = p.device.unwrap();
        assert_eq!(d.speed, Speed::Super);
        let ports = d.hub.unwrap().ports;
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[0].device.as_ref().unwrap().vid, 1);
        assert_eq!(
            (ports[1].key.as_str(), ports[1].hub_path.as_str()),
            ("2-2", "9-2")
        );
        // Two ordinary devices cannot share a socket.
        assert!(join(port("a", 1, dev(1)), port("b", 2, dev(2))).is_err());
    }
    #[test]
    fn chips_and_sockets_nobody_paired() {
        let id = r"PCI\VEN_1B21&DEV_2426&SUBSYS_7E12&REV_01\4&1";
        assert_eq!(pci_chip(id), Some((0x1b21, 0x2426)));
        assert_eq!(pci_chip(r"ROOT\USB"), None);
        let port = |number, usb3: bool, props: u8| RawPort {
            number,
            connection: vec![0; 35],
            v2: vec![0, 0, 0, 0, 0, 0, 0, 0, if usb3 { 4 } else { 3 }, 0, 0, 0],
            connector: vec![0, 0, 0, 0, 0, 0, 0, 0, props, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        let decode = |instance: &str, ports| {
            let raw = RawHub {
                instance: instance.into(),
                ports,
                ..Default::default()
            };
            raw.decode().ports
        };
        // Bit 0: a person can reach it, bit 3: USB-C.
        let p = decode(id, vec![port(1, true, 9), port(2, true, 1)]);
        assert_eq!((p[0].usb4, p[1].usb4), (true, false));
        let p = decode("", vec![port(1, true, 9), port(6, false, 1)]);
        assert_eq!(
            (p[0].usb4, p[0].unpaired, p[1].unpaired),
            (false, false, true)
        );
        // Nothing fast is left over, so the slow one is really slow.
        let p = decode("", vec![port(1, true, 0), port(6, false, 1)]);
        assert!(!p[1].unpaired);
    }
    #[test]
    fn a_person_can_pair_what_the_firmware_did_not() {
        let port = |number, usb3, unpaired| Port {
            key: format!("k{number}"),
            number,
            usb3,
            unpaired,
            ..Default::default()
        };
        let snap = |ports| {
            let inner = Hub {
                ports,
                ..Default::default()
            };
            let mut outer = port(1, true, false);
            outer.companion = Some(9);
            outer.device = Some(Device {
                hub: Some(inner),
                ..Default::default()
            });
            Snapshot {
                roots: vec![Hub {
                    ports: vec![outer],
                    ..Default::default()
                }],
                ..Default::default()
            }
        };
        let mut s = snap(vec![
            port(2, false, true),
            port(3, false, true),
            port(7, true, false),
        ]);
        let keys = |s: &Snapshot, key| {
            let v = s.halves(key);
            v.iter().map(|p| p.key.clone()).collect::<Vec<_>>()
        };
        assert_eq!(keys(&s, "k2"), ["k7"]);
        assert_eq!(keys(&s, "k7"), ["k2", "k3"]);
        assert!(keys(&s, "k1").is_empty() && keys(&s, "?").is_empty());
        assert!(!s.unite("k2", "k3") && !s.unite("k1", "k2"));
        assert!(s.unite("k7", "k3"));
        let p = s.find("k3").unwrap();
        assert_eq!((p.usb3, p.unpaired, p.companion), (true, false, Some(7)));
        assert!(s.find("k7").is_none());
        // No fast half is left, so this one is just slow.
        assert!(!s.find("k2").unwrap().unpaired && keys(&s, "k2").is_empty());
        // One device in each: these are two sockets after all.
        let mut full = [port(2, false, true), port(7, true, false)];
        for p in &mut full {
            p.device = Some(Device::default())
        }
        let mut s = snap(full.into());
        assert!(!s.unite("k2", "k7"));
        let numbers: Vec<_> = s.ports().iter().map(|p| p.number).collect();
        assert_eq!(numbers, [1, 2, 7]);
    }
    #[test]
    fn hubs_can_be_named_to_windows() {
        let path = r"\\.\USB#ROOT_HUB30#4&2A&0&0#{f18a0e88-c30c-11d0-8815-00a0c906bed8}";
        assert_eq!(
            hub_instance(path).as_deref(),
            Some(r"USB\ROOT_HUB30\4&2A&0&0")
        );
        assert_eq!(hub_instance("PCI1"), None);
        assert_eq!(hub_instance("USB##x"), None);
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
