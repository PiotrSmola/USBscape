use super::*;
use plist::Value;
use std::os::unix::fs::MetadataExt;

pub(super) fn bus(b: &nusb::BusInfo) -> (String, u8, bool) {
    (format!("IOKit/{:08x}", b.location_id()), 0, false)
}
pub(super) fn routers() -> Vec<thunderbolt::Router> {
    let out = Command::new("/usr/sbin/system_profiler")
        .args(["SPThunderboltDataType", "-json"])
        .output();
    let report = out
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok());
    report.map_or_else(Vec::new, |r| thunderbolt::profiler(&r))
}
pub(super) fn owner(d: &DeviceInfo) -> String {
    d.location_id().to_string()
}
pub(super) fn pair_buses(hubs: Vec<Hub>) -> Vec<Hub> {
    hubs
}
pub(super) fn holders(mount: &str) -> Vec<String> {
    // Given a mount point, lsof lists every open file on that volume.
    let Ok(out) = Command::new("/usr/sbin/lsof")
        .args(["-w", "-Fc", "--", mount])
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix('c').map(str::to_owned))
        .collect()
}
pub(super) fn port_count(_: &DeviceInfo) -> u8 {
    0
}
pub(super) fn enrich(_: &DeviceInfo, _: &mut Device, _: &mut Identity, _: &mut Details) {}

fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_dictionary()?.get(key)
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    get(v, key).and_then(Value::as_string).unwrap_or_default()
}
fn number(v: &Value, key: &str) -> Option<u64> {
    get(v, key)?.as_unsigned_integer()
}
fn children<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    get(v, key).and_then(Value::as_array).into_iter().flatten()
}
fn query(program: &str, args: &[&str]) -> io::Result<Value> {
    let out = Command::new(program).args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other("diskutil / ioreg"));
    }
    // ioreg can return success with no matching USB nodes on a VM.
    if program == "/usr/sbin/ioreg" && out.stdout.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Array(Vec::new()));
    }
    Value::from_reader(std::io::Cursor::new(out.stdout)).map_err(io::Error::other)
}
fn collect_media(node: &Value, parent: u64, map: &mut HashMap<String, u64>) {
    let loc = number(node, "locationID").unwrap_or(parent);
    let bsd = string(node, "BSD Name");
    if loc != 0 && bsd.starts_with("disk") {
        map.insert(bsd.to_string(), loc);
    }
    for child in children(node, "IORegistryEntryChildren") {
        collect_media(child, loc, map)
    }
}
/// Partitions that no mounted volume lies on.
fn unopened(disk: &Value, opened: &[String]) -> Vec<Partition> {
    let kind = |v: &Value| match string(v, "Content") {
        "Apple_APFS" => "APFS",
        "Apple_HFS" | "Apple_HFSX" => "HFS+",
        "Windows_NTFS" => "NTFS",
        "Windows_FAT_32" | "DOS_FAT_32" => "FAT32",
        "Windows_FAT_16" | "DOS_FAT_16" => "FAT16",
        "EFI" => "EFI",
        "Linux_Swap" | "Linux Swap" => "swap",
        "Linux_LVM" => "LVM",
        s if s.starts_with("Linux") => "Linux",
        // diskutil knows some kinds only by their number.
        s if s.starts_with("0FC63DAF") => "Linux",
        s if s.starts_with("CA7D7CCB") => "LUKS",
        _ => "",
    };
    children(disk, "Partitions")
        .filter(|p| string(p, "MountPoint").is_empty())
        .filter(|p| !opened.iter().any(|o| o == string(p, "DeviceIdentifier")))
        .map(|p| Partition {
            fs: kind(p).into(),
            size: number(p, "Size").unwrap_or(0),
            label: string(p, "VolumeName").into(),
        })
        .collect()
}
pub(super) fn blocks() -> io::Result<Vec<Block>> {
    let tree = query(
        "/usr/sbin/ioreg",
        &["-a", "-r", "-c", "IOUSBHostDevice", "-l"],
    )?;
    let mut locations = HashMap::new();
    for node in tree.as_array().into_iter().flatten() {
        collect_media(node, 0, &mut locations)
    }
    let mut result = HashMap::new();
    let mut opened = Vec::new();
    for entry in std::fs::read_dir("/Volumes")?.flatten() {
        let path = entry.path();
        if path.is_symlink() || !path.is_dir() {
            continue;
        }
        let Some(mount) = path.to_str() else { continue };
        let Ok(d) = query("/usr/sbin/diskutil", &["info", "-plist", mount]) else {
            continue;
        };
        // The slot of the computer itself, which is a part of its inside.
        let slot = string(&d, "BusProtocol") == "Secure Digital";
        if string(&d, "MountPoint") != mount
            || !slot && get(&d, "Internal").and_then(Value::as_boolean) != Some(false)
        {
            continue;
        }
        let mut part = string(&d, "DeviceIdentifier");
        if let Some(store) = children(&d, "APFSPhysicalStores").next() {
            let physical = string(store, "DeviceIdentifier");
            if !physical.is_empty() {
                part = physical
            }
        }
        let Some(suffix) = part.strip_prefix("disk") else {
            continue;
        };
        let Some(disk) = suffix.split('s').next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let name = format!("disk{disk}");
        let loc = match locations.get(&name).or_else(|| locations.get(part)) {
            Some(loc) => loc.to_string(),
            None if slot => String::new(),
            None => continue,
        };
        opened.push(part.to_owned());
        let uuid = string(&d, "VolumeUUID");
        if uuid.is_empty() {
            continue;
        }
        let stats = fs2::statvfs(&path)?;
        let b = result.entry(name.clone()).or_insert_with(|| Block {
            card: slot.then(|| sd::Slot {
                instance: format!("SD-{uuid}"),
                name: string(&d, "MediaName").into(),
                size: number(&d, "TotalSize").unwrap_or(0),
                ..Default::default()
            }),
            owner: loc.clone(),
            number: Some(disk),
            disk: name,
            ..Default::default()
        });
        b.mounts.push(Volume {
            drive: mount.into(),
            guid: format!("{uuid}:{loc}"),
            serial: path.metadata()?.dev() as _,
            disk,
            total: stats.total_space(),
            free: stats.available_space(),
            // diskutil may call FAT32 "MS-DOS FAT32". Keep the same file
            // segment limit as Windows and Linux when checking large sticks.
            fs: match string(&d, "FilesystemName") {
                name if name.to_ascii_uppercase().ends_with("FAT32") => "FAT32",
                name => name,
            }
            .into(),
            label: string(&d, "VolumeName").into(),
            sector: number(&d, "DeviceBlockSize").unwrap_or(512) as _,
            system: false,
        });
    }
    let args = ["list", "-plist", "external", "physical"];
    let list = (!locations.is_empty()).then(|| query("/usr/sbin/diskutil", &args));
    for disk in list
        .iter()
        .flatten()
        .flat_map(|l| children(l, "AllDisksAndPartitions"))
    {
        let name = string(disk, "DeviceIdentifier").to_owned();
        let parts = unopened(disk, &opened);
        let Some(loc) = locations.get(&name).filter(|_| !parts.is_empty()) else {
            continue;
        };
        let b = result.entry(name.clone()).or_insert_with(|| Block {
            owner: loc.to_string(),
            number: name.strip_prefix("disk").and_then(|n| n.parse().ok()),
            disk: name,
            ..Default::default()
        });
        b.parts = parts
    }
    Ok(result.into_values().collect())
}
/// Volumes appear in one folder, whatever they come from.
pub(super) fn media() -> Vec<String> {
    let entries = std::fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten();
    let mut all: Vec<_> = entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}
/// The same command takes a card out of a reader and a stick out of a port.
pub(super) fn eject(b: &Block, _: bool) -> io::Result<()> {
    if Command::new("/usr/sbin/diskutil")
        .args(["eject", &b.disk])
        .status()?
        .success()
    {
        Ok(())
    } else {
        Err(io::Error::other("diskutil eject"))
    }
}
/// macOS passes no questions on to USB disks. What it knows by itself is
/// whether the disk expects to fail, and that only for few of them.
pub(super) fn health(disk: u32, _: u16, _: u16) -> Result<Health, Cause> {
    let args = ["info", "-plist", &format!("disk{disk}")];
    let d = query("/usr/sbin/diskutil", &args).map_err(|e| Cause::System(e.to_string()))?;
    let is = |key: &str| get(&d, key).and_then(Value::as_boolean) == Some(true);
    if string(&d, "DeviceIdentifier").is_empty() {
        return Err(Cause::Gone);
    }
    if is("RemovableMedia") {
        return Err(Cause::Stick);
    }
    let failing = match string(&d, "SMARTStatus") {
        "Verified" => false,
        "Failing" | "About to Fail" => true,
        _ => return Err(Cause::Silent),
    };
    Ok(Health {
        model: string(&d, "MediaName").into(),
        turns: is("SolidState").then_some(1),
        failing: Some(failing),
        ..Default::default()
    })
}
