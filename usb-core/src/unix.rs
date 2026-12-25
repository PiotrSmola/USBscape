//! nusb uses sysfs/netlink on Linux and IOKit on macOS. Reading metadata
//! requires no claim on the device or its interfaces.
use super::*;
use futures_lite::{StreamExt, future::block_on};
use nusb::{DeviceInfo, MaybeFuture};
use std::{collections::HashMap, io, process::Command, sync::mpsc::Sender};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod os;

#[derive(Default)]
struct Block {
    /// The USB device it belongs to.
    owner: String,
    disk: String,
    /// The number by which `health` finds it.
    number: Option<u32>,
    mounts: Vec<Volume>,
    /// Partitions that are not mounted.
    parts: Vec<Partition>,
    protected: bool,
    /// No medium inside, as in a reader without a card.
    empty: bool,
    /// A card in a slot of the computer, which has no owner.
    card: Option<sd::Slot>,
}
fn speed(s: Option<nusb::Speed>) -> Speed {
    match s {
        Some(nusb::Speed::Low) => Speed::Low,
        Some(nusb::Speed::Full) => Speed::Full,
        Some(nusb::Speed::High) => Speed::High,
        Some(nusb::Speed::Super) => Speed::Super,
        Some(nusb::Speed::SuperPlus) => Speed::Plus,
        _ => Speed::Unknown,
    }
}
fn info(d: &DeviceInfo, blocks: &[Block]) -> Device {
    let name = d
        .product_string()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("USB {:04X}:{:04X}", d.vendor_id(), d.product_id()));
    let mut facts = Details {
        product: name.clone(),
        manufacturer: d.manufacturer_string().unwrap_or_default().into(),
        serial: d.serial_number().unwrap_or_default().into(),
        ..Default::default()
    };
    let interfaces = d
        .interfaces()
        .map(|i| {
            format!(
                "{:02} · {:02X} {}",
                i.interface_number(),
                i.class(),
                i.interface_string().unwrap_or_default()
            )
        })
        .collect();
    let codes = d
        .interfaces()
        .map(|i| [i.class(), i.subclass(), i.protocol()])
        .collect();
    let mut id = Identity {
        name,
        codes,
        manufacturer: facts.manufacturer.clone(),
        class: format!("USB {:02X}", d.class()),
        instance: if facts.serial.is_empty() {
            format!("{}-{:?}", d.bus_id(), d.port_chain())
        } else {
            facts.serial.clone()
        },
        interfaces,
        ..Default::default()
    };
    let mut dev = Device {
        speed: speed(d.speed()),
        vid: d.vendor_id(),
        pid: d.product_id(),
        class: d.class(),
        status: 1,
        ..Default::default()
    };
    os::enrich(d, &mut dev, &mut id, &mut facts);
    dev.max_speed = dev.speed.max(if d.usb_version() >= 0x300 {
        Speed::Super
    } else {
        Speed::Unknown
    });
    id.facts = Some(facts);
    let owner = os::owner(d);
    for b in blocks
        .iter()
        .filter(|b| !owner.is_empty() && b.owner == owner)
    {
        id.disks.extend(b.number);
        id.volumes.extend(b.mounts.iter().cloned());
        id.parts.extend(b.parts.iter().cloned());
        id.empty.extend(b.empty.then(|| b.disk.clone()));
    }
    dev.id = id;
    dev
}
fn add(hub: &mut Hub, chain: &[u8], device: Device, count: u8) {
    let Some((&number, tail)) = chain.split_first() else {
        return;
    };
    let n = u16::from(number);
    if n == 0 {
        return;
    }
    let path = hub.path.clone();
    let key = format!("{path}#{n}");
    let index = match hub.ports.iter().position(|p| p.number == n) {
        Some(i) => i,
        None => {
            hub.ports.push(Port {
                number: n,
                key: key.clone(),
                hub_path: path.clone(),
                ..Default::default()
            });
            hub.ports.len() - 1
        }
    };
    let port = &mut hub.ports[index];
    if tail.is_empty() {
        let mut d = device;
        port.usb3 = d.speed >= Speed::Super || hub.usb3;
        if count > 0 || d.class == 9 {
            d.hub = Some(new_hub(
                key,
                d.id.name.clone(),
                count,
                d.speed >= Speed::Super,
            ));
        }
        port.device = Some(d);
    } else {
        let d = port.device.get_or_insert_with(|| Device {
            id: Identity {
                name: "USB Hub".into(),
                ..Default::default()
            },
            ..Default::default()
        });
        let child = d
            .hub
            .get_or_insert_with(|| new_hub(key, d.id.name.clone(), 0, false));
        add(child, tail, device, count);
    }
    hub.ports.sort_by_key(|p| p.number);
}
fn new_hub(path: String, name: String, n: u8, usb3: bool) -> Hub {
    let ports = (1..=n)
        .map(|i| Port {
            key: format!("{path}#{i}"),
            number: i.into(),
            hub_path: path.clone(),
            usb3,
            ..Default::default()
        })
        .collect();
    Hub {
        path,
        name,
        ports,
        usb3,
        ..Default::default()
    }
}
pub fn capture() -> Capture {
    let mut roots = HashMap::new();
    let mut out = Capture::default();
    match nusb::list_buses().wait() {
        Ok(buses) => {
            for b in buses {
                let (path, ports, fast) = os::bus(&b);
                let name = format!("{} · {}", b.system_name().unwrap_or("USB"), b.bus_id());
                roots.insert(b.bus_id().to_string(), new_hub(path, name, ports, fast));
            }
        }
        Err(e) => out.warnings.push(e.to_string()),
    }
    let blocks = os::blocks().unwrap_or_else(|e| {
        out.warnings.push(e.to_string());
        vec![]
    });
    match nusb::list_devices().wait() {
        Ok(ds) => {
            let mut list = ds.collect::<Vec<_>>();
            list.sort_by_key(|d| d.port_chain().len());
            for d in list {
                let bus = d.bus_id().to_string();
                let h = roots
                    .entry(bus.clone())
                    .or_insert_with(|| new_hub(bus.clone(), format!("USB · {bus}"), 0, false));
                add(h, d.port_chain(), info(&d, &blocks), os::port_count(&d));
            }
        }
        Err(e) => out.warnings.push(e.to_string()),
    }
    out.native = os::pair_buses(roots.into_values().collect());
    out.native.sort_by(|a, b| a.path.cmp(&b.path));
    out.native.extend(thunderbolt::build(os::routers()));
    let cards = blocks.into_iter().filter_map(|b| {
        let slot = b.card?;
        Some(sd::Slot {
            disks: b.number.into_iter().collect(),
            volumes: b.mounts,
            parts: b.parts,
            ..slot
        })
    });
    out.native.extend(sd::build(cards.collect()));
    out
}
/// Changes when a card comes or goes. No USB event tells about that.
pub fn media(_: &[String]) -> Vec<String> {
    os::media()
}
/// Programs that keep a file or folder on the mounted volume open.
pub fn holders(drive: &str) -> Vec<String> {
    let mut names = os::holders(drive);
    names.sort();
    names.dedup();
    names
}
pub fn details(port: &Port) -> Result<Details, u32> {
    port.device
        .as_ref()
        .and_then(|d| d.id.facts.clone())
        .ok_or(1)
}
/// What a disk tells about its condition. Asking needs an administrator.
pub fn health(disk: u32, vid: u16, pid: u16) -> Result<Health, Cause> {
    os::health(disk, vid, pid)
}
/// Free and total bytes.
pub fn free_space(drive: &str) -> Option<[u64; 2]> {
    let stats = fs2::statvfs(drive).ok()?;
    Some([stats.available_space(), stats.total_space()])
}
pub fn volume_info(drive: &str) -> io::Result<Volume> {
    os::blocks()?
        .into_iter()
        .flat_map(|b| b.mounts)
        .find(|v| v.drive == drive)
        .ok_or(io::ErrorKind::NotFound.into())
}
pub fn eject(instance: &str) -> io::Result<()> {
    let ds = nusb::list_devices().wait().map_err(io::Error::other)?;
    let mut matches = ds.filter(|d| info(d, &[]).id.instance == instance);
    let d = matches.next().ok_or(io::ErrorKind::NotFound)?;
    if matches.next().is_some() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let owner = os::owner(&d);
    let mut blocks = os::blocks()?.into_iter().filter(|b| b.owner == owner);
    let b = blocks.next().ok_or(io::ErrorKind::NotFound)?;
    if b.protected || b.mounts.is_empty() || blocks.next().is_some() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    os::eject(&b, false)
}
/// Let go of a card and leave its reader alone.
pub fn eject_card(drives: &[String]) -> io::Result<()> {
    let mut found = false;
    for b in os::blocks()? {
        if !b.mounts.iter().any(|m| drives.contains(&m.drive)) {
            continue;
        }
        if b.protected {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        os::eject(&b, true)?;
        found = true;
    }
    if found {
        Ok(())
    } else {
        Err(io::ErrorKind::NotFound.into())
    }
}
pub fn watch(tx: Sender<()>) -> Option<()> {
    let mut changes = nusb::watch_devices().ok()?;
    std::thread::spawn(move || {
        block_on(async move {
            while changes.next().await.is_some() {
                if tx.send(()).is_err() {
                    break;
                }
                // Desktop automount is asynchronous after a USB arrival.
                std::thread::sleep(std::time::Duration::from_secs(2));
                if tx.send(()).is_err() {
                    break;
                }
            }
        })
    });
    Some(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_and_sparse_ports() {
        let mut h = new_hub("pci".into(), "usb".into(), 4, true);
        add(
            &mut h,
            &[3],
            Device {
                class: 9,
                ..Default::default()
            },
            4,
        );
        add(
            &mut h,
            &[3, 4],
            Device {
                vid: 42,
                ..Default::default()
            },
            0,
        );
        let c = Capture {
            native: vec![h],
            ..Default::default()
        };
        let s = c.decode(3);
        assert_eq!(s.ports().len(), 8);
        assert_eq!(s.find("pci#3#4").unwrap().device.as_ref().unwrap().vid, 42);
        assert!(s.find("pci#3#1").unwrap().device.is_none());
    }
    #[test]
    fn system_is_never_an_eligible_target() {
        assert!(free_space("/").is_some_and(|v| v[0] <= v[1]));
        assert!(free_space("/no/such/drive").is_none());
        assert!(!volume_info("/").is_ok_and(|v| !v.system))
    }
}
