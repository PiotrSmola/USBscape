use super::*;
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

fn read(p: &Path, key: &str) -> String {
    fs::read_to_string(p.join(key))
        .unwrap_or_default()
        .trim()
        .into()
}
pub(super) fn routers() -> Vec<thunderbolt::Router> {
    thunderbolt::sysfs(Path::new("/sys/bus/thunderbolt/devices"))
}
fn ports(p: &Path) -> u8 {
    read(p, "maxchild").parse().unwrap_or(0)
}
pub(super) fn bus(b: &nusb::BusInfo) -> (String, u8, bool) {
    let p = b
        .sysfs_path()
        .canonicalize()
        .unwrap_or_else(|_| b.sysfs_path().into());
    let fast = read(&p, "speed").parse::<u32>().unwrap_or_default() > 480;
    let host = p.parent().unwrap_or(&p);
    (
        format!("{}#{}", host.display(), if fast { "ss" } else { "hs" }),
        ports(&p),
        fast,
    )
}
/// `usb2-port3` -> 3
fn port_number(name: &str) -> Option<u16> {
    name.rsplit_once("-port")?.1.parse().ok()
}
/// A host has one bus per speed class. sysfs links the two halves of a socket
/// as peers and describes soldered or unused ports.
pub(super) fn pair_buses(hubs: Vec<Hub>) -> Vec<Hub> {
    let mut meta = HashMap::new();
    for entry in fs::read_dir("/sys/bus/usb/devices")
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(bus) = name
            .strip_prefix("usb")
            .filter(|n| n.parse::<u16>().is_ok())
        else {
            continue;
        };
        let Ok(dir) = entry.path().canonicalize() else {
            continue;
        };
        let fast = read(&dir, "speed").parse::<u32>().unwrap_or_default() > 480;
        let host = dir.parent().unwrap_or(&dir).display().to_string();
        let path = format!("{host}#{}", if fast { "ss" } else { "hs" });
        let ports = fs::read_dir(dir.join(format!("{bus}-0:1.0")));
        for port in ports.into_iter().flatten().flatten() {
            let file = port.file_name();
            let Some(n) = port_number(&file.to_string_lossy()) else {
                continue;
            };
            let dir: PathBuf = port.path();
            let peer = fs::read_link(dir.join("peer"))
                .ok()
                .and_then(|p| port_number(&p.file_name()?.to_string_lossy()));
            meta.insert((path.clone(), n), (read(&dir, "connect_type"), peer));
        }
    }
    merge(hubs, &meta)
}
type Ports = HashMap<(String, u16), (String, Option<u16>)>;
fn merge(mut hubs: Vec<Hub>, meta: &Ports) -> Vec<Hub> {
    for hub in &mut hubs {
        for p in &mut hub.ports {
            let kind = meta
                .get(&(hub.path.clone(), p.number))
                .map(|m| m.0.as_str());
            p.internal = matches!(kind, Some("hardwired" | "not used"));
        }
    }
    let mut out = Vec::new();
    while let Some(mut hub) = hubs.pop() {
        let sides = hub.path.rsplit_once('#');
        let Some((host, side @ ("ss" | "hs"))) = sides else {
            out.push(hub);
            continue;
        };
        let twin = format!("{host}#{}", if side == "ss" { "hs" } else { "ss" });
        let Some(i) = hubs.iter().position(|h| h.path == twin) else {
            out.push(hub);
            continue;
        };
        let mut fast = hubs.remove(i);
        if hub.path.ends_with("#ss") {
            std::mem::swap(&mut hub, &mut fast);
        }
        let mut rest = std::mem::take(&mut fast.ports);
        let mut ports = Vec::new();
        for slow in std::mem::take(&mut hub.ports) {
            let peer = meta
                .get(&(hub.path.clone(), slow.number))
                .and_then(|m| m.1)
                .and_then(|n| rest.iter().position(|p| p.number == n));
            match peer {
                Some(i) => match join(slow, rest.remove(i)) {
                    Ok(p) => ports.push(p),
                    Err(pair) => ports.extend([pair.0, pair.1]),
                },
                None => ports.push(slow),
            }
        }
        ports.append(&mut rest);
        out.push(Hub {
            ports,
            usb3: true,
            ..hub
        });
    }
    out
}
pub(super) fn holders(mount: &str) -> Vec<String> {
    let on_drive = |p: PathBuf| fs::read_link(p).is_ok_and(|t| t.starts_with(mount));
    let mut names = Vec::new();
    for p in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let dir = p.path();
        if !dir.join("fd").is_dir() {
            continue;
        }
        let open = fs::read_dir(dir.join("fd"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|f| on_drive(f.path()));
        if open || on_drive(dir.join("cwd")) {
            names.push(read(&dir, "comm"))
        }
    }
    names
}
pub(super) fn owner(d: &DeviceInfo) -> String {
    d.sysfs_path()
        .canonicalize()
        .unwrap_or_default()
        .to_string_lossy()
        .into()
}
pub(super) fn port_count(d: &DeviceInfo) -> u8 {
    ports(d.sysfs_path())
}
pub(super) fn enrich(d: &DeviceInfo, dev: &mut Device, id: &mut Identity, facts: &mut Details) {
    let p = d.sysfs_path();
    id.node = p.file_name().unwrap_or_default().to_string_lossy().into();
    let descriptors = fs::read(p.join("descriptors")).unwrap_or_default();
    if let Some(header) = descriptors.get(..18) {
        dev.descriptor = header.to_vec();
        facts.config = descriptors[18..].iter().take(16384).copied().collect();
    }
    if read(p, "speed") == "20000" {
        dev.speed = Speed::Dual;
    }
    // Newer kernels expose the BOS descriptor next to the others.
    if let Ok(bos) = fs::read(p.join("bos_descriptors")) {
        facts.max_speed = bos_speed(&bos);
    }
    facts.power_ma = read(p, "bMaxPower")
        .trim_end_matches("mA")
        .trim()
        .parse()
        .ok();
    for entry in fs::read_dir(p).into_iter().flatten().flatten() {
        let path = entry.path();
        if let Ok(driver) = fs::read_link(path.join("driver"))
            && let Some(s) = driver.file_name()
        {
            let driver = s.to_string_lossy();
            if !id.driver.is_empty() {
                id.driver.push_str(", ")
            }
            id.driver.push_str(&driver);
        }
        for item in fs::read_dir(path).into_iter().flatten().flatten() {
            if item.file_name().to_string_lossy().starts_with("tty") {
                id.interfaces
                    .push(item.file_name().to_string_lossy().into());
            }
        }
    }
}
fn attr<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn protected(path: &str) -> bool {
    !["/media/", "/mnt/", "/run/media/"]
        .iter()
        .any(|base| path.starts_with(base))
}
/// Partitions with content that is not mounted anywhere.
fn unopened(disk: &Value) -> Vec<Partition> {
    fn used(part: &Value) -> bool {
        list(&part["mountpoints"]).any(Value::is_string) || list(&part["children"]).any(used)
    }
    let whole = list(&disk["children"]).next().is_none();
    let all = list(&disk["children"]).chain(whole.then_some(disk));
    all.filter(|p| !used(p))
        // An empty reader for cards is a disk of zero bytes.
        .filter(|p| p["size"].as_u64().unwrap_or(0) > 0)
        .map(|p| Partition {
            fs: partition::spelled(attr(p, "fstype")).into(),
            size: p["size"].as_u64().unwrap_or(0),
            label: attr(p, "label").into(),
        })
        .collect()
}
pub(super) fn blocks() -> io::Result<Vec<Block>> {
    let output = Command::new("lsblk")
        .args([
            "--json",
            "--bytes",
            "--output",
            "NAME,TYPE,TRAN,RO,FSTYPE,LABEL,UUID,MOUNTPOINTS,PATH,MAJ:MIN,LOG-SEC,SERIAL,SIZE",
        ])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("lsblk"));
    }
    let data: Value = serde_json::from_slice(&output.stdout)?;
    let mut result = vec![];
    for disk in list(&data["blockdevices"]).filter(|d| d["tran"] == "usb" && d["type"] == "disk") {
        let path = Path::new("/sys/class/block")
            .join(attr(disk, "name"))
            .canonicalize()?;
        let Some(usb) = path
            .ancestors()
            .find(|p| p.join("idVendor").is_file() && p.join("idProduct").is_file())
        else {
            continue;
        };
        let mut b = Block {
            owner: usb.to_string_lossy().into(),
            disk: attr(disk, "path").into(),
            mounts: vec![],
            parts: vec![],
            protected: false,
        };
        for part in std::iter::once(disk).chain(list(&disk["children"])) {
            if !matches!(attr(part, "type"), "disk" | "part") || part["ro"] == true {
                b.protected = true;
                continue;
            }
            for mount in list(&part["mountpoints"]).filter_map(Value::as_str) {
                if protected(mount) {
                    b.protected = true;
                    continue;
                }
                let Ok(meta) = fs::metadata(mount) else {
                    continue;
                };
                let Ok(src) = fs::metadata(attr(part, "path")) else {
                    continue;
                };
                if meta.dev() != src.rdev()
                    || fs::canonicalize(mount).ok().as_deref() != Some(Path::new(mount))
                {
                    continue;
                }
                let stats = fs2::statvfs(mount)?;
                let uuid = attr(part, "uuid");
                if uuid.is_empty() {
                    b.protected = true;
                    continue;
                }
                let fs = partition::spelled(attr(part, "fstype"));
                b.mounts.push(Volume {
                    drive: mount.into(),
                    guid: format!("{uuid}:{}:{}", attr(disk, "serial"), b.owner),
                    serial: meta.dev() as _,
                    disk: fs::metadata(&b.disk)?.rdev() as _,
                    total: stats.total_space(),
                    free: stats.available_space(),
                    fs: fs.into(),
                    label: attr(part, "label").into(),
                    sector: part["log-sec"].as_u64().unwrap_or(512) as _,
                    system: false,
                });
            }
        }
        b.parts = unopened(disk);
        for v in &mut b.mounts {
            v.system = b.protected
        }
        result.push(b);
    }
    Ok(result)
}
pub(super) fn eject(b: &Block) -> io::Result<()> {
    for v in &b.mounts {
        let part = Command::new("findmnt")
            .args(["-n", "-o", "SOURCE", "--mountpoint", &v.drive])
            .output()?;
        let dev = String::from_utf8_lossy(&part.stdout);
        if !part.status.success()
            || !dev.trim().starts_with("/dev/")
            || !Command::new("udisksctl")
                .args([
                    "unmount",
                    "--block-device",
                    dev.trim(),
                    "--no-user-interaction",
                ])
                .status()?
                .success()
        {
            return Err(io::Error::other("udisksctl unmount"));
        }
    }
    if Command::new("udisksctl")
        .args([
            "power-off",
            "--block-device",
            &b.disk,
            "--no-user-interaction",
        ])
        .status()?
        .success()
    {
        Ok(())
    } else {
        Err(io::Error::other("udisksctl power-off"))
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn peers_become_one_socket() {
        use super::*;
        let side = |name: &str, n| new_hub(format!("/pci#{name}"), name.into(), n, name == "ss");
        let mut fast = side("ss", 2);
        fast.ports[0].device = Some(Device {
            vid: 7,
            ..Default::default()
        });
        let mut meta = Ports::new();
        meta.insert(("/pci#hs".into(), 3), ("hotplug".into(), Some(1)));
        meta.insert(("/pci#hs".into(), 4), ("hardwired".into(), None));
        let hubs = merge(vec![fast, side("hs", 4), side("other", 1)], &meta);
        assert_eq!(hubs.len(), 2);
        let h = hubs.iter().find(|h| h.path == "/pci#hs").unwrap();
        assert_eq!(h.ports.len(), 5);
        let p = &h.ports[2];
        assert_eq!(
            (p.key.as_str(), p.companion, p.usb3),
            ("/pci#hs#3", Some(3), true)
        );
        assert_eq!(p.device.as_ref().unwrap().vid, 7);
        assert!(h.ports[3].internal && !h.ports[0].usb3);
    }
    #[test]
    fn finds_programs_using_a_folder() {
        let dir = std::env::temp_dir().join(format!("usbscape-hold-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let f = std::fs::File::create(dir.join("busy")).unwrap();
        let me = std::fs::read_to_string("/proc/self/comm").unwrap();
        let names = super::holders(dir.to_str().unwrap());
        assert!(names.iter().any(|n| n == me.trim()), "{names:?}");
        drop(f);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn allow_external_mounts_only() {
        for p in ["/", "/boot", "/usr", "/home", "/mediafake/a"] {
            assert!(super::protected(p));
        }
        for p in ["/mnt/USB", "/media/jan/USB", "/run/media/user/My Drive"] {
            assert!(!super::protected(p));
        }
    }
}
