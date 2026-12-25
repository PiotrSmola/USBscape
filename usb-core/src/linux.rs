use super::*;
use serde_json::Value;
use smart::{Data, Line, Reply};
use std::{
    ffi::c_void,
    fs::{self, File},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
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
        for card in fs::read_dir(path.join("net"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = card.file_name().to_string_lossy().into_owned();
            id.interfaces.push(format!("Net · {name}"));
            id.radio |= card.path().join("phy80211").exists();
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
/// A memory card by its folder in sysfs. Storage soldered to the board is on the
/// same bus, but calls itself MMC.
fn card(dir: &Path, size: u64) -> Option<sd::Slot> {
    if read(dir, "type") != "SD" {
        return None;
    }
    let id = |key: &str| u32::from_str_radix(read(dir, key).trim_start_matches("0x"), 16).ok();
    let serial = read(dir, "serial");
    Some(sd::Slot {
        instance: format!("SD-{}", read(dir, "cid")),
        serial: serial.trim_start_matches("0x").to_uppercase(),
        maker: id("manfid").and_then(|n| u8::try_from(n).ok()),
        name: read(dir, "name"),
        size,
        card: Card {
            class: sd::classes(&read(dir, "ssr")),
            made: read(dir, "date"),
            ..Default::default()
        },
        ..Default::default()
    })
}
/// Which cards are in, how big every drive is, and what is mounted. The desktop
/// mounts a drive some time after it appears.
pub(super) fn media() -> Vec<String> {
    let mut all = Vec::new();
    for e in fs::read_dir("/sys/block").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("sd") || name.starts_with("mmcblk") {
            all.push(format!("{name} {}", read(&e.path(), "size")))
        }
    }
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let ours = |l: &&str| l.starts_with("/dev/sd") || l.starts_with("/dev/mmcblk");
    let place = |l: &str| l.split(' ').take(2).collect::<Vec<_>>().join(" ");
    all.extend(mounts.lines().filter(ours).map(place));
    all.sort();
    all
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
    for disk in list(&data["blockdevices"]).filter(|d| d["type"] == "disk") {
        let name = attr(disk, "name");
        let path = Path::new("/sys/class/block").join(name);
        let size = disk["size"].as_u64().unwrap_or(0);
        let card = if name.starts_with("mmcblk") {
            card(&path.join("device"), size)
        } else {
            None
        };
        if disk["tran"] != "usb" && card.is_none() {
            continue;
        }
        let path = path.canonicalize()?;
        let usb = path
            .ancestors()
            .find(|p| p.join("idVendor").is_file() && p.join("idProduct").is_file());
        if usb.is_none() && card.is_none() {
            continue;
        }
        let mut b = Block {
            owner: usb.unwrap_or(Path::new("")).to_string_lossy().into(),
            disk: attr(disk, "path").into(),
            number: fs::metadata(attr(disk, "path")).ok().map(|m| m.rdev() as _),
            empty: size == 0,
            card,
            ..Default::default()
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
/// Takes the power from a device. A reader keeps it when only its card goes.
pub(super) fn eject(b: &Block, card: bool) -> io::Result<()> {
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
    if card {
        return Ok(());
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
/// `sg_io_hdr` of the kernel.
#[repr(C)]
struct Request {
    interface: i32,
    direction: i32,
    command_len: u8,
    sense_max: u8,
    parts: u16,
    len: u32,
    data: *mut c_void,
    command: *const u8,
    sense: *mut u8,
    timeout: u32,
    flags: u32,
    id: i32,
    user: *mut c_void,
    status: u8,
    masked: u8,
    message: u8,
    sense_len: u8,
    host: u16,
    driver: u16,
    left: i32,
    duration: u32,
    info: u32,
}
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<Request>() == 88);
impl Line for File {
    fn send(&mut self, command: &[u8], data: Data) -> Result<Reply, Cause> {
        const SG_IO: u64 = 0x2285;
        let (direction, data, len) = match data {
            Data::None => (-1, null_mut(), 0),
            Data::Out(b) => (-2, b.as_ptr().cast_mut().cast(), b.len()),
            Data::In(b) => (-3, b.as_mut_ptr().cast(), b.len()),
        };
        let mut sense = [0; 32];
        let mut r = Request {
            interface: i32::from(b'S'),
            direction,
            command_len: command.len() as _,
            sense_max: sense.len() as _,
            parts: 0,
            len: len as _,
            data,
            command: command.as_ptr(),
            sense: sense.as_mut_ptr(),
            timeout: 12_000,
            flags: 0,
            id: 0,
            user: null_mut(),
            status: 0,
            masked: 0,
            message: 0,
            sense_len: 0,
            host: 0,
            driver: 0,
            left: 0,
            duration: 0,
            info: 0,
        };
        // SAFETY: Every pointer outlives the call, which returns when the
        // command is done. The kernel only reads what goes out.
        if unsafe { libc::ioctl(self.as_raw_fd(), SG_IO as _, &mut r) } != 0 {
            let e = io::Error::last_os_error();
            return match e.raw_os_error() {
                Some(libc::EPERM | libc::EACCES) => Err(Cause::Rights),
                Some(libc::ENODEV | libc::ENXIO) => Err(Cause::Gone),
                _ => Ok(Reply::default()),
            };
        }
        Ok(Reply {
            // The driver marks an answer that comes with sense data.
            good: r.status == 0 && r.host == 0 && r.driver & 0xf7 == 0,
            sense: sense[..usize::from(r.sense_len).min(32)].into(),
        })
    }
}
pub(super) fn health(disk: u32, vid: u16, pid: u16) -> Result<Health, Cause> {
    let d = u64::from(disk);
    let path = format!("/sys/dev/block/{}:{}", libc::major(d), libc::minor(d));
    let path = fs::canonicalize(path).map_err(|_| Cause::Gone)?;
    if read(&path, "removable") == "1" {
        return Err(Cause::Stick);
    }
    let name = path.file_name().unwrap_or_default();
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(Path::new("/dev").join(name));
    let mut file = file.map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => Cause::Rights,
        io::ErrorKind::NotFound => Cause::Gone,
        _ => Cause::System(e.to_string()),
    })?;
    smart::read(&mut file, vid, pid)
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
    fn cards_but_no_soldered_storage() {
        let dir = std::env::temp_dir().join(format!("usbscape-card-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let put = |key: &str, v: &str| std::fs::write(dir.join(key), v).unwrap();
        put("type", "MMC\n");
        assert!(super::card(&dir, 1).is_none());
        for (key, v) in [
            ("type", "SD\n"),
            ("name", "SU08G\n"),
            ("manfid", "0x000003\n"),
            ("serial", "0x1a2b3c4d\n"),
            ("date", "03/2024\n"),
        ] {
            put(key, v)
        }
        let s = super::card(&dir, 7_948_206_080).unwrap();
        assert_eq!((s.name.as_str(), s.maker), ("SU08G", Some(3)));
        assert_eq!((s.serial.as_str(), s.size), ("1A2B3C4D", 7_948_206_080));
        assert_eq!(s.card.made, "03/2024");
        std::fs::remove_dir_all(dir).unwrap();
        // Without any change the answer has to stay the same.
        assert_eq!(super::media(), super::media());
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
