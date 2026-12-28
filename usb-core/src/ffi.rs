//! All unsafe USB calls are confined here. No code on the GUI thread opens a hub.
use super::*;
use smart::{Data, Line, Reply};
use std::{
    collections::HashMap,
    io,
    mem::{offset_of, zeroed},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    sync::mpsc::Sender,
};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::*, Usb::*},
        Foundation::*,
        Storage::{FileSystem::*, IscsiDisc::*},
        System::{
            IO::*, Ioctl::*, RestartManager::*, SystemInformation::GetSystemWindowsDirectoryW,
            Threading::CreateEventW,
        },
    },
    core::GUID,
};
/// CTL_CODE(FILE_DEVICE_USB, 289, METHOD_BUFFERED, FILE_ANY_ACCESS), absent
/// from windows-sys.
const IOCTL_SUPERSPEEDPLUS: u32 = 0x0022_0484;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|c| *c == 0).next().unwrap_or_default())
}
fn code() -> u32 {
    unsafe { GetLastError() }
}
struct Handle(OwnedHandle);
impl Handle {
    fn open(path: &str, access: u32) -> Result<Self, u32> {
        // SAFETY: NUL-terminated path, non-inheritable handle, ownership transferred once.
        unsafe {
            let h = CreateFileW(
                wide(path).as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                Err(code())
            } else {
                Ok(Self(OwnedHandle::from_raw_handle(h)))
            }
        }
    }
    fn hub(path: &str) -> Result<Self, u32> {
        Self::open(path, GENERIC_WRITE).or_else(|_| Self::open(path, 0))
    }
    fn ioctl(&self, op: u32, mut buf: Vec<u8>) -> Result<Vec<u8>, u32> {
        // SAFETY: The buffer, OVERLAPPED and event stay alive until completion,
        // including after cancellation. No other request uses this event.
        unsafe {
            let h = self.0.as_raw_handle();
            let e = CreateEventW(null(), 1, 0, null());
            if e.is_null() {
                return Err(code());
            }
            let event = OwnedHandle::from_raw_handle(e);
            let mut ov = OVERLAPPED {
                hEvent: event.as_raw_handle(),
                ..zeroed()
            };
            let mut n = 0;
            let len = buf.len() as u32;
            let p = buf.as_mut_ptr().cast::<std::ffi::c_void>();
            let bare = [
                IOCTL_STORAGE_GET_DEVICE_NUMBER,
                IOCTL_DISK_GET_DRIVE_LAYOUT_EX,
            ];
            let (input, input_len) = if bare.contains(&op) {
                (null(), 0)
            } else {
                (p.cast_const(), len)
            };
            if DeviceIoControl(h, op, input, input_len, p, len, &mut n, &mut ov) == 0 {
                let err = code();
                if err != ERROR_IO_PENDING {
                    return Err(err);
                }
                // A disk that sleeps has to wake up first.
                let limit = match op {
                    IOCTL_SCSI_PASS_THROUGH => 15_000,
                    _ => 2000,
                };
                if GetOverlappedResultEx(h, &ov, &mut n, limit, 0) == 0 {
                    let err = code();
                    CancelIoEx(h, &ov);
                    GetOverlappedResult(h, &ov, &mut n, 1);
                    return Err(err);
                }
            }
            buf.truncate(n as usize);
            Ok(buf)
        }
    }
    fn query(&self, op: u32, port: u16, len: usize) -> Result<Vec<u8>, u32> {
        let mut b = vec![0; len];
        b[0..4].copy_from_slice(&u32::from(port).to_le_bytes());
        if op == IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2 {
            b[4..8].copy_from_slice(&16u32.to_le_bytes());
            b[8] = 4;
        } else if op == IOCTL_SUPERSPEEDPLUS {
            b[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        }
        self.ioctl(op, b)
    }
    fn name(&self, op: u32, port: u16) -> Result<String, u32> {
        let at = if op == IOCTL_USB_GET_ROOT_HUB_NAME {
            4
        } else {
            8
        };
        let b = self.query(op, port, 8192)?;
        let name = wide_string(b.get(at..).ok_or(ERROR_INVALID_DATA)?);
        if name.is_empty() {
            Err(ERROR_INVALID_DATA)
        } else {
            Ok(name)
        }
    }
}

// SetupAPI returns a variable length, DWORD-aligned detail record.
fn interfaces(guid: &GUID) -> Result<Vec<(u32, String)>, u32> {
    unsafe {
        let set = SetupDiGetClassDevsW(
            guid,
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if set == -1 {
            return Err(code());
        }
        let mut out = Vec::new();
        for index in 0..4096 {
            let mut interface = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as _,
                ..zeroed()
            };
            if SetupDiEnumDeviceInterfaces(set, null(), guid, index, &mut interface) == 0 {
                break;
            }
            let mut info = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as _,
                ..zeroed()
            };
            let mut buf = vec![0u32; 8192];
            let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &interface,
                detail,
                (buf.len() * 4) as _,
                null_mut(),
                &mut info,
            ) != 0
            {
                let bytes = std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), buf.len() * 4);
                out.push((info.DevInst, wide_string(&bytes[4..])));
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        Ok(out)
    }
}
fn property(dev: u32, key: DEVPROPKEY) -> String {
    let mut buffer = [0u16; 4096];
    let mut n = size_of_val(&buffer) as u32;
    let mut kind = 0;
    if unsafe {
        CM_Get_DevNode_PropertyW(dev, &key, &mut kind, buffer.as_mut_ptr().cast(), &mut n, 0)
    } == CR_SUCCESS
    {
        string(&buffer)
    } else {
        String::new()
    }
}
fn instance(dev: u32) -> String {
    let mut b = [0u16; 512];
    unsafe {
        CM_Get_Device_IDW(dev, b.as_mut_ptr(), b.len() as _, 0);
    }
    string(&b)
}
fn friendly(dev: u32) -> String {
    [
        DEVPKEY_Device_BusReportedDeviceDesc,
        DEVPKEY_Device_FriendlyName,
        DEVPKEY_Device_DeviceDesc,
    ]
    .into_iter()
    .map(|key| property(dev, key))
    .find(|s| !s.is_empty())
    .unwrap_or_default()
}
/// The USB4 connection manager of Windows 11 keeps the link of a router in these
/// properties. They are not documented, so other values than the known ones are
/// ignored (see `thunderbolt::nodes`).
const USB4_LINK: GUID = GUID::from_u128(0x5df7e321_1c1b_4ce2_b4fa_55f4a5bc2cb6);
fn property_number(dev: u32, key: DEVPROPKEY) -> Option<u32> {
    let mut b = [0u8; 8];
    let (mut n, mut kind) = (b.len() as u32, 0);
    let done = unsafe { CM_Get_DevNode_PropertyW(dev, &key, &mut kind, b.as_mut_ptr(), &mut n, 0) }
        == CR_SUCCESS;
    (done && matches!(n, 1 | 2 | 4)).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn routers() -> Vec<thunderbolt::Router> {
    let link = |dev, pid| {
        let fmtid = USB4_LINK;
        property_number(dev, DEVPROPKEY { fmtid, pid })
    };
    let nodes = present("USB4").into_iter().map(|dev| {
        let mut parent = 0;
        let has = unsafe { CM_Get_Parent(&mut parent, dev, 0) } == CR_SUCCESS;
        // The bus reports a bare name, the friendly one has maker and model.
        let name = property(dev, DEVPKEY_Device_FriendlyName);
        thunderbolt::Node {
            instance: instance(dev),
            parent: if has { instance(parent) } else { String::new() },
            name: if name.is_empty() { friendly(dev) } else { name },
            speed: link(dev, 20),
            width: link(dev, 21),
        }
    });
    thunderbolt::nodes(nodes.collect())
}
/// Devices of one enumerator that are plugged in now.
fn present(enumerator: &str) -> Vec<u32> {
    let mut found = Vec::new();
    let filter = wide(enumerator);
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    unsafe {
        let mut n = 0;
        if CM_Get_Device_ID_List_SizeW(&mut n, filter.as_ptr(), flags) != CR_SUCCESS {
            return found;
        }
        let mut ids = vec![0u16; n as usize + 1024];
        if CM_Get_Device_ID_ListW(filter.as_ptr(), ids.as_mut_ptr(), ids.len() as _, flags)
            != CR_SUCCESS
        {
            return found;
        }
        for id in ids.split(|c| *c == 0).take_while(|s| !s.is_empty()) {
            // Slice points inside the multistring, use an owned terminator as well.
            let mut terminated = id.to_vec();
            terminated.push(0);
            let mut dev = 0;
            if CM_Locate_DevNodeW(&mut dev, terminated.as_ptr(), 0) == CR_SUCCESS {
                found.push(dev)
            }
        }
    }
    found
}
fn devnodes() -> HashMap<String, u32> {
    let keyed = present("USB").into_iter().map(|dev| {
        let key = property(dev, DEVPKEY_Device_Driver);
        (key.to_ascii_uppercase(), dev)
    });
    keyed.filter(|(key, _)| !key.is_empty()).collect()
}
fn number(path: &str) -> Option<u32> {
    let b = Handle::open(path, 0)
        .ok()?
        .query(IOCTL_STORAGE_GET_DEVICE_NUMBER, 0, 12)
        .ok()?;
    if dword(&b, 0)? != FILE_DEVICE_DISK {
        return None;
    }
    dword(&b, 4).filter(|v| *v != u32::MAX)
}
/// The number that a volume has in the partition table of its disk.
fn slot(drive: &str) -> Option<u32> {
    let h = Handle::open(&format!(r"\\.\{drive}"), 0).ok()?;
    let b = h.query(IOCTL_STORAGE_GET_DEVICE_NUMBER, 0, 12).ok()?;
    dword(&b, 8)
}
/// Partitions of a disk that Windows gives no drive letter or cannot read.
fn rest(disk: u32, volumes: &[Volume]) -> Vec<Partition> {
    let path = format!(r"\\.\PhysicalDrive{disk}");
    // The table itself needs no rights at all.
    let table = Handle::open(&path, 0).ok().and_then(|h| {
        h.query(IOCTL_DISK_GET_DRIVE_LAYOUT_EX, 0, 48 + 144 * 128)
            .ok()
    });
    let on_disk = volumes.iter().filter(|v| v.disk == disk);
    let known: Vec<_> = on_disk.filter_map(|v| slot(&v.drive)).collect();
    let mut all = partition::layout(&table.unwrap_or_default());
    all.retain(|e| !known.contains(&e.number));
    // A disk without a table is one volume, and that one was just found.
    if known.contains(&0) {
        all.clear()
    }
    all.into_iter()
        .map(|e| {
            let part = format!(
                r"\\?\GLOBALROOT\Device\Harddisk{disk}\Partition{}",
                e.number
            );
            // Content can be read only by an administrator, except on some
            // removable drives. Without it the kind from the table has to do.
            let name = head(&part, 0).or_else(|| head(&path, e.start));
            Partition {
                fs: name.unwrap_or(e.kind).into(),
                size: e.size,
                label: String::new(),
            }
        })
        .collect()
}
fn head(path: &str, start: u64) -> Option<&'static str> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut b = vec![0; partition::HEAD];
    f.read_exact(&mut b).ok()?;
    partition::detect(&b)
}
/// Free and total bytes.
pub fn free_space(drive: &str) -> Option<[u64; 2]> {
    let root = wide(&format!("{drive}\\"));
    let (mut free, mut total) = (0, 0);
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, null_mut()) };
    (ok != 0).then_some([free, total])
}
pub fn volume_info(drive: &str) -> io::Result<Volume> {
    if drive.len() != 2 || !drive.as_bytes()[0].is_ascii_uppercase() || !drive.ends_with(':') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let root = wide(&format!("{drive}\\"));
    let p = root.as_ptr();
    let mut windows = [0u16; 512];
    let (mut fs, mut label, mut guid) = ([0u16; 64], [0u16; 261], [0u16; 128]);
    let (mut total, mut free, mut sector, mut serial) = (0, 0, 0, 0);
    let disk = number(&format!(r"\\.\{drive}")).ok_or(io::ErrorKind::NotFound)?;
    unsafe {
        if GetSystemWindowsDirectoryW(windows.as_mut_ptr(), windows.len() as _) == 0
            || GetVolumeNameForVolumeMountPointW(p, guid.as_mut_ptr(), guid.len() as _) == 0
            || GetVolumeInformationW(
                p,
                label.as_mut_ptr(),
                label.len() as _,
                &mut serial,
                null_mut(),
                null_mut(),
                fs.as_mut_ptr(),
                fs.len() as _,
            ) == 0
            || GetDiskFreeSpaceW(p, null_mut(), &mut sector, null_mut(), null_mut()) == 0
            || GetDiskFreeSpaceExW(p, &mut free, &mut total, null_mut()) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    // A drive can have 512-byte logical sectors and 4 KiB physical sectors.
    // Request alignment on the volume; use the filesystem result as a fallback.
    if let Ok(handle) = Handle::open(&format!(r"\\.\{drive}"), 0)
        && let Ok(b) = handle.query(
            IOCTL_STORAGE_QUERY_PROPERTY,
            StorageAccessAlignmentProperty as u16,
            size_of::<STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR>(),
        )
    {
        sector = sector
            .max(dword(&b, 16).unwrap_or_default())
            .max(dword(&b, 20).unwrap_or_default());
    }
    let system = string(&windows).to_ascii_uppercase().starts_with(drive);
    Ok(Volume {
        drive: drive.to_owned(),
        guid: string(&guid),
        fs: string(&fs),
        label: string(&label),
        disk,
        serial,
        total,
        free,
        sector,
        system,
    })
}
/// Counts how often the medium in a drive was changed. None without a medium.
fn medium(drive: &str) -> Option<u32> {
    let handle = Handle::open(&format!(r"\\.\{drive}"), 0).ok()?;
    let b = handle.query(IOCTL_STORAGE_CHECK_VERIFY2, 0, 4).ok()?;
    Some(dword(&b, 0).unwrap_or_default())
}
/// Changes when a card comes or goes. No USB event tells about that.
pub fn media(drives: &[String]) -> Vec<String> {
    let state = |d: &String| format!("{d} {:?}", medium(d));
    drives.iter().map(state).collect()
}
/// A disk in a slot for cards that is no USB device, and whether it can be one
/// at all: storage soldered to the board is on the same bus.
fn slotted(instance: &str, path: &str) -> bool {
    let bus = || {
        let handle = Handle::open(path, 0).ok()?;
        let b = handle.query(IOCTL_STORAGE_QUERY_PROPERTY, 0, 1024).ok()?;
        dword(&b, offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType))
    };
    instance.starts_with(r"PCISTOR\")
        || instance.starts_with(r"SD\") && bus() != Some(BusTypeMmc as u32)
}
struct Inventory {
    nodes: HashMap<String, u32>,
    disks: HashMap<u32, u32>,
    /// Device node and disk number of cards in a slot of the computer.
    cards: Vec<(u32, u32)>,
    volumes: Vec<Volume>,
    /// Drive letters without a medium behind them, by disk number.
    empty: Vec<(u32, String)>,
    parts: HashMap<u32, Vec<Partition>>,
}
impl Inventory {
    fn load() -> Self {
        let nodes = devnodes();
        let mut disks = HashMap::new();
        let mut cards = Vec::new();
        for (dev, path) in interfaces(&GUID_DEVINTERFACE_DISK).unwrap_or_default() {
            if slotted(&instance(dev), &path) {
                cards.extend(number(&path).map(|n| (dev, n)));
                continue;
            }
            let mut parent = dev;
            for _ in 0..16 {
                if instance(parent).starts_with("USB\\") {
                    if let Some(num) = number(&path) {
                        disks.insert(dev, num);
                    }
                    break;
                }
                if unsafe { CM_Get_Parent(&mut parent, parent, 0) } != CR_SUCCESS {
                    break;
                }
            }
        }
        let usb = disks.values().copied();
        let ours: HashSet<u32> = cards.iter().map(|c| c.1).chain(usb).collect();
        let (mut volumes, mut empty) = (Vec::new(), Vec::new());
        if !ours.is_empty() {
            let mask = unsafe { GetLogicalDrives() };
            for (i, c) in ('A'..='Z').enumerate() {
                if mask & (1 << i) == 0
                    || !matches!(
                        unsafe { GetDriveTypeW(wide(&format!("{c}:\\")).as_ptr()) },
                        2 | 3
                    )
                {
                    continue;
                }
                let drive = format!("{c}:");
                let Some(n) = number(&format!(r"\\.\{drive}")).filter(|n| ours.contains(n)) else {
                    continue;
                };
                match volume_info(&drive) {
                    Ok(v) => volumes.push(v),
                    // Unformatted is not the same as absent.
                    Err(_) if medium(&drive).is_none() => empty.push((n, drive)),
                    Err(_) => {}
                }
            }
        }
        let parts = ours.iter().map(|n| (*n, rest(*n, &volumes))).collect();
        Self {
            nodes,
            disks,
            cards,
            volumes,
            empty,
            parts,
        }
    }
    /// Cards in the slots of the computer itself. A slot without one says nothing.
    fn slots(&self) -> Vec<sd::Slot> {
        let mut all: Vec<_> = self
            .cards
            .iter()
            .filter(|(_, n)| !self.empty.iter().any(|e| e.0 == *n))
            .map(|&(dev, n)| {
                let instance = instance(dev);
                let (maker, name) = sd::printed(&instance);
                let size = Handle::open(&format!(r"\\.\PhysicalDrive{n}"), 0)
                    .and_then(|h| h.query(IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, 0, 256))
                    .ok()
                    .and_then(|b| {
                        Some(u64::from(dword(&b, 24)?) | u64::from(dword(&b, 28)?) << 32)
                    });
                sd::Slot {
                    name: if name.is_empty() { friendly(dev) } else { name },
                    instance,
                    maker,
                    size: size.unwrap_or(0),
                    volumes: self
                        .volumes
                        .iter()
                        .filter(|v| v.disk == n)
                        .cloned()
                        .collect(),
                    parts: self.parts.get(&n).cloned().unwrap_or_default(),
                    disks: vec![n],
                    ..Default::default()
                }
            })
            .collect();
        // Behind the last backslash is the place, which a card does not change.
        all.sort_by(|a, b| {
            a.instance
                .rsplit('\\')
                .next()
                .cmp(&b.instance.rsplit('\\').next())
        });
        all
    }
    fn identity(&self, driver: &str, hub: bool) -> Identity {
        let Some(&dev) = self.nodes.get(&driver.to_ascii_uppercase()) else {
            return Identity::default();
        };
        let mut problem = 0;
        unsafe {
            CM_Get_DevNode_Status(&mut 0, &mut problem, dev, 0);
        }
        let mut id = Identity {
            instance: instance(dev),
            name: friendly(dev),
            problem,
            manufacturer: property(dev, DEVPKEY_Device_Manufacturer),
            class: property(dev, DEVPKEY_Device_Class),
            service: property(dev, DEVPKEY_Device_Service),
            driver: property(dev, DEVPKEY_Device_DriverVersion),
            ..Default::default()
        };
        if hub {
            return id;
        }
        let mut work = vec![dev];
        let mut inputs = Vec::new();
        let mut seen = HashSet::new();
        while let Some(node) = work.pop() {
            if !seen.insert(node) || seen.len() > 128 {
                break;
            }
            let compatible = property(node, DEVPKEY_Device_CompatibleIds);
            inputs.extend(kind::input_code(&instance(node), &compatible));
            if let Some(&n) = self.disks.get(&node) {
                id.disks.push(n);
                id.parts
                    .extend(self.parts.get(&n).into_iter().flatten().cloned());
                id.volumes
                    .extend(self.volumes.iter().filter(|v| v.disk == n).cloned());
                let empty = self.empty.iter().filter(|e| e.0 == n);
                id.empty.extend(empty.map(|e| e.1.clone()));
            }
            // Sound endpoints are numbered by direction: 0 plays, 1 records.
            let path = instance(node).to_ascii_uppercase();
            id.plays |= path.starts_with(r"SWD\MMDEVAPI\{0.0.0.");
            id.hears |= path.starts_with(r"SWD\MMDEVAPI\{0.0.1.");
            if node != dev {
                let name = property(node, DEVPKEY_Device_FriendlyName);
                let name = if name.is_empty() {
                    friendly(node)
                } else {
                    name
                };
                id.interfaces
                    .push(format!("{} · {name}", property(node, DEVPKEY_Device_Class)));
                if self.disks.contains_key(&node) && !name.is_empty() {
                    id.name = name
                }
            }
            let mut child = 0;
            unsafe {
                if CM_Get_Child(&mut child, node, 0) == CR_SUCCESS {
                    for _ in 0..128 {
                        work.push(child);
                        if CM_Get_Sibling(&mut child, child, 0) != CR_SUCCESS {
                            break;
                        }
                    }
                }
            }
        }
        // Child nodes come in any order, the interface numbers do not.
        inputs.sort_unstable();
        id.codes = inputs.into_iter().map(|(_, code)| code).collect();
        id
    }
    fn scan(&self, hub: &mut RawHub, depth: u8) -> Result<(), u32> {
        if depth > 7 {
            return Err(ERROR_INVALID_DATA);
        }
        let h = Handle::hub(&hub.path)?;
        hub.info = h.query(
            IOCTL_USB_GET_NODE_INFORMATION,
            0,
            size_of::<USB_NODE_INFORMATION>(),
        )?;
        hub.extended = h
            .query(
                IOCTL_USB_GET_HUB_INFORMATION_EX,
                0,
                size_of::<USB_HUB_INFORMATION_EX>(),
            )
            .unwrap_or_default();
        let n = word(&hub.extended, 4)
            .filter(|x| *x != 0)
            .unwrap_or(u16::from(*hub.info.get(6).ok_or(ERROR_INVALID_DATA)?));
        if n > 255 || n == 0 {
            return Err(ERROR_INVALID_DATA);
        }
        for number in 1..=n {
            let mut raw = RawPort {
                number,
                ..Default::default()
            };
            match h.query(IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX, number, 4096) {
                Ok(b) => raw.connection = b,
                Err(e) => {
                    raw.error = Some(e);
                    hub.ports.push(raw);
                    continue;
                }
            }
            raw.v2 = h
                .query(IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2, number, 16)
                .unwrap_or_default();
            raw.connector = h
                .query(IOCTL_USB_GET_PORT_CONNECTOR_PROPERTIES, number, 4096)
                .unwrap_or_default();
            if dword(&raw.connection, 31).is_some_and(|s| s != 0) {
                // Only a SuperSpeedPlus link has lane data; Windows 10 1709+.
                if dword(&raw.v2, 12).is_some_and(|f| f & 4 != 0) {
                    raw.plus = h
                        .query(IOCTL_SUPERSPEEDPLUS, number, 24)
                        .unwrap_or_default();
                }
                let child = raw.connection.get(24) == Some(&1);
                if let Ok(driver) = h.name(IOCTL_USB_GET_NODE_CONNECTION_DRIVERKEY_NAME, number) {
                    raw.id = self.identity(&driver, child);
                }
                if child {
                    let mut sub = RawHub {
                        name: raw.id.name.clone(),
                        location: format!("{}#USB({number})", hub.location),
                        ..Default::default()
                    };
                    sub.error = h
                        .name(IOCTL_USB_GET_NODE_CONNECTION_NAME, number)
                        .and_then(|name| {
                            sub.path = format!(r"\\.\{name}");
                            self.scan(&mut sub, depth + 1)
                        })
                        .err();
                    raw.child = Some(sub);
                }
            }
            hub.ports.push(raw);
        }
        Ok(())
    }
}
pub fn capture() -> Capture {
    let mut output = Capture::default();
    let inv = Inventory::load();
    let list = match interfaces(&GUID_DEVINTERFACE_USB_HOST_CONTROLLER) {
        Ok(v) => v,
        Err(e) => {
            output.warnings.push(format!("SetupAPI {e}"));
            return output;
        }
    };
    for (dev, path) in list {
        let mut location = property(dev, DEVPKEY_Device_LocationPaths);
        if location.is_empty() {
            location = instance(dev)
        }
        // The bus knows a controller only by its class. Maker and version are in
        // the friendly name.
        let name = property(dev, DEVPKEY_Device_FriendlyName);
        let mut root = RawHub {
            name: if name.is_empty() { friendly(dev) } else { name },
            instance: instance(dev),
            location: format!("{location}#USBROOT(0)"),
            ..Default::default()
        };
        root.error = Handle::hub(&path)
            .and_then(|h| h.name(IOCTL_USB_GET_ROOT_HUB_NAME, 0))
            .and_then(|name| {
                root.path = format!(r"\\.\{name}");
                inv.scan(&mut root, 0)
            })
            .err();
        output.roots.push(root);
    }
    output.native = thunderbolt::build(routers());
    output.native.extend(sd::build(inv.slots()));
    output
}
pub fn details(port: &Port) -> Result<Details, u32> {
    let dev = port.device.as_ref().ok_or(ERROR_NOT_FOUND)?;
    let handle = Handle::hub(&port.hub_path)?;
    let get = |kind: u8, index: u8, lang: u16, n: u16| {
        let mut b = vec![0; 12 + n as usize];
        b[..2].copy_from_slice(&port.number.to_le_bytes());
        b[4..8].copy_from_slice(&[0x80, 6, index, kind]);
        b[8..10].copy_from_slice(&lang.to_le_bytes());
        b[10..12].copy_from_slice(&n.to_le_bytes());
        let reply = handle.ioctl(IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION, b)?;
        reply.get(12..).map(Vec::from).ok_or(ERROR_INVALID_DATA)
    };
    let header = get(2, 0, 0, 9)?;
    let len = word(&header, 2).unwrap_or(9).clamp(9, 16384);
    let config = get(2, 0, 0, len).unwrap_or(header);
    let lang = get(3, 0, 0, 255)
        .ok()
        .and_then(|s| word(&s, 2))
        .unwrap_or(0x409);
    // Only devices reporting USB 2.1 or later have a BOS descriptor.
    let max_speed = (word(&dev.descriptor, 2).unwrap_or(0) >= 0x201)
        .then(|| {
            let n = word(&get(15, 0, 0, 5).ok()?, 2)?.clamp(5, 4096);
            bos_speed(&get(15, 0, 0, n).ok()?)
        })
        .flatten();
    let string_at = |pos: usize| {
        dev.descriptor
            .get(pos)
            .filter(|i| **i != 0)
            .and_then(|i| get(3, *i, lang, 255).ok())
            .and_then(|s| descriptor_string(&s))
            .unwrap_or_default()
    };
    Ok(Details {
        serial: string_at(16),
        product: string_at(15),
        manufacturer: string_at(14),
        power_ma: power_ma(&config, dev.speed),
        max_speed,
        config,
    })
}
impl Line for Handle {
    fn send(&mut self, command: &[u8], data: Data) -> Result<Reply, Cause> {
        const SENSE: usize = size_of::<SCSI_PASS_THROUGH>();
        const START: usize = (SENSE + 32).next_multiple_of(16);
        let (direction, len) = match &data {
            Data::None => (SCSI_IOCTL_DATA_UNSPECIFIED, 0),
            Data::In(b) => (SCSI_IOCTL_DATA_IN, b.len()),
            Data::Out(b) => (SCSI_IOCTL_DATA_OUT, b.len()),
        };
        let mut cdb = [0; 16];
        cdb[..command.len()].copy_from_slice(command);
        let head = SCSI_PASS_THROUGH {
            Length: SENSE as _,
            CdbLength: command.len() as _,
            SenseInfoLength: 32,
            DataIn: direction as _,
            DataTransferLength: len as _,
            TimeOutValue: 12,
            DataBufferOffset: START,
            SenseInfoOffset: SENSE as _,
            Cdb: cdb,
            ..unsafe { zeroed() }
        };
        let mut b = vec![0; START + len];
        // SAFETY: The buffer is longer than the plain structure at its start.
        unsafe {
            b.as_mut_ptr()
                .cast::<SCSI_PASS_THROUGH>()
                .write_unaligned(head)
        };
        if let Data::Out(from) = &data {
            b[START..].copy_from_slice(from)
        }
        let b = match self.ioctl(IOCTL_SCSI_PASS_THROUGH, b) {
            Ok(b) => b,
            Err(ERROR_ACCESS_DENIED) => return Err(Cause::Rights),
            Err(
                ERROR_FILE_NOT_FOUND
                | ERROR_NO_SUCH_DEVICE
                | ERROR_DEVICE_NOT_CONNECTED
                | ERROR_DEV_NOT_EXIST,
            ) => return Err(Cause::Gone),
            // The chip or its driver knows no such command.
            Err(_) => return Ok(Reply::default()),
        };
        if let Data::In(into) = data
            && let Some(from) = b.get(START..)
        {
            let n = from.len().min(into.len());
            into[..n].copy_from_slice(&from[..n])
        }
        Ok(Reply {
            good: b.get(offset_of!(SCSI_PASS_THROUGH, ScsiStatus)) == Some(&0),
            sense: b.get(SENSE..SENSE + 32).unwrap_or_default().into(),
        })
    }
}
/// What a disk tells about its condition. Asking needs an administrator.
pub fn health(disk: u32, vid: u16, pid: u16) -> Result<Health, Cause> {
    let path = format!(r"\\.\PhysicalDrive{disk}");
    let failed = |e| match e {
        ERROR_ACCESS_DENIED => Cause::Rights,
        ERROR_FILE_NOT_FOUND => Cause::Gone,
        e => Cause::System(io::Error::from_raw_os_error(e as _).to_string()),
    };
    let handle = Handle::open(&path, 0).map_err(failed)?;
    let about = handle
        .query(IOCTL_STORAGE_QUERY_PROPERTY, 0, 1024)
        .map_err(failed)?;
    if about.get(offset_of!(STORAGE_DEVICE_DESCRIPTOR, RemovableMedia)) == Some(&1) {
        return Err(Cause::Stick);
    }
    let mut handle = Handle::open(&path, GENERIC_READ | GENERIC_WRITE).map_err(failed)?;
    smart::read(&mut handle, vid, pid)
}
pub fn eject(instance_id: &str) -> Result<(), u32> {
    if !instance_id.starts_with("USB\\VID_") {
        return Err(ERROR_INVALID_DATA);
    }
    unsafe {
        let mut dev = 0;
        let rc = CM_Locate_DevNodeW(&mut dev, wide(instance_id).as_ptr(), 0);
        if rc != CR_SUCCESS {
            return Err(rc);
        }
        // With a veto buffer Windows reports the reason instead of a balloon.
        let (mut kind, mut name) = (0, [0u16; 260]);
        let rc = CM_Request_Device_EjectW(dev, &mut kind, name.as_mut_ptr(), name.len() as _, 0);
        if rc == CR_SUCCESS && kind == 0 {
            Ok(())
        } else {
            Err(if rc == CR_SUCCESS {
                CR_REMOVE_VETOED
            } else {
                rc
            })
        }
    }
}
/// Let go of a card and leave its reader alone.
pub fn eject_card(drives: &[String]) -> Result<(), u32> {
    let open = |d: &String| {
        if d.len() != 2 || !d.ends_with(':') {
            return Err(ERROR_INVALID_DATA);
        }
        Handle::open(&format!(r"\\.\{d}"), GENERIC_READ | GENERIC_WRITE)
    };
    let all: Vec<_> = drives.iter().map(open).collect::<Result<_, _>>()?;
    // Fails for as long as any program has a file open there.
    let locked = |h: &Handle| {
        let mut last = Ok(vec![]);
        for _ in 0..10 {
            last = h.ioctl(FSCTL_LOCK_VOLUME, vec![0; 8]);
            if last.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        last
    };
    all.iter().try_for_each(|h| locked(h).map(drop))?;
    for h in &all {
        h.ioctl(FSCTL_DISMOUNT_VOLUME, vec![0; 8])?;
        // Everything is written by now. Slots inside a computer may not know
        // this request, their cards can be taken out all the same.
        let _ = h.ioctl(IOCTL_STORAGE_EJECT_MEDIA, vec![0; 8]);
    }
    if all.is_empty() {
        Err(ERROR_NOT_FOUND)
    } else {
        Ok(())
    }
}
/// Programs with open files on a drive, from Restart Manager. It works on file
/// names, so walk the tree with a limit on both count and time.
pub fn holders(drive: &str) -> Vec<String> {
    const FILES: usize = 20_000;
    let start = std::time::Instant::now();
    let mut dirs = vec![std::path::PathBuf::from(format!("{drive}\\"))];
    let mut files = Vec::new();
    while let Some(dir) = dirs.pop() {
        if files.len() >= FILES || start.elapsed().as_secs() >= 3 {
            break;
        }
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(t) if t.is_dir() => dirs.push(entry.path()),
                Ok(t) if t.is_file() => files.push(wide(&entry.path().to_string_lossy())),
                _ => {}
            }
        }
    }
    let mut names = Vec::new();
    for batch in files.chunks(2000) {
        names.extend(using(batch));
    }
    names.sort();
    names.dedup();
    names
}
fn using(files: &[Vec<u16>]) -> Vec<String> {
    let paths: Vec<_> = files.iter().map(|f| f.as_ptr()).collect();
    let mut names = Vec::new();
    // SAFETY: every path is NUL-terminated and outlives the call; the session
    // is always closed; RmGetList never writes more than `n` records.
    unsafe {
        let (mut session, mut key) = (0, [0u16; CCH_RM_SESSION_KEY as usize + 1]);
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
            return names;
        }
        let none = null();
        if RmRegisterResources(
            session,
            paths.len() as _,
            paths.as_ptr(),
            0,
            null(),
            0,
            none,
        ) == 0
        {
            let mut list = vec![zeroed::<RM_PROCESS_INFO>(); 64];
            let (mut needed, mut n, mut reboot) = (0, list.len() as u32, 0);
            let rc = RmGetList(session, &mut needed, &mut n, list.as_mut_ptr(), &mut reboot);
            if rc == 0 || rc == ERROR_MORE_DATA {
                names.extend(
                    list[..list.len().min(n as usize)]
                        .iter()
                        .map(|p| string(&p.strAppName))
                        .filter(|s| !s.is_empty()),
                );
            }
        }
        RmEndSession(session);
    }
    names
}
pub struct Watch {
    registrations: Vec<HCMNOTIFICATION>,
    _sender: Box<Sender<()>>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        for h in &self.registrations {
            unsafe {
                CM_Unregister_Notification(*h);
            }
        }
    }
}
pub fn watch(tx: Sender<()>) -> Option<Watch> {
    unsafe extern "system" fn notify(
        _: HCMNOTIFICATION,
        ctx: *const std::ffi::c_void,
        _: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        // Registration holds the boxed sender until Unregister has drained callbacks.
        let _ = unsafe { &*ctx.cast::<Sender<()>>() }.send(());
        0
    }
    let sender = Box::new(tx);
    let mut registrations = Vec::new();
    for guid in [
        GUID_DEVINTERFACE_USB_DEVICE,
        GUID_DEVINTERFACE_USB_HUB,
        GUID_DEVINTERFACE_VOLUME,
        GUID_DEVINTERFACE_DISK,
    ] {
        unsafe {
            let mut filter = CM_NOTIFY_FILTER {
                cbSize: size_of::<CM_NOTIFY_FILTER>() as _,
                FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
                ..zeroed()
            };
            filter.u.DeviceInterface.ClassGuid = guid;
            let mut h = null_mut();
            if CM_Register_Notification(
                &filter,
                (&*sender as *const Sender<()>).cast(),
                Some(notify),
                &mut h,
            ) == CR_SUCCESS
            {
                registrations.push(h)
            }
        }
    }
    if registrations.is_empty() {
        None
    } else {
        Some(Watch {
            registrations,
            _sender: sender,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_sdk_layout() {
        assert_eq!(
            offset_of!(USB_NODE_CONNECTION_INFORMATION_EX, ConnectionStatus),
            31
        );
        assert_eq!(offset_of!(USB_NODE_CONNECTION_INFORMATION_EX, Speed), 23);
        assert_eq!(offset_of!(USB_HUB_INFORMATION, HubIsBusPowered) + 4, 75);
        assert_eq!(
            offset_of!(USB_PORT_CONNECTOR_PROPERTIES, CompanionPortNumber),
            14
        );
        assert_eq!(offset_of!(USB_DESCRIPTOR_REQUEST, Data), 12);
        assert_eq!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType), 28);
        assert_eq!(offset_of!(DISK_GEOMETRY_EX, DiskSize), 24);
    }
    #[test]
    fn restart_manager_names_this_process() {
        let path = std::env::temp_dir().join(format!("usbscape-hold-{}", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        let list = [wide(&path.to_string_lossy())];
        assert_eq!(using(&list).len(), 1);
        drop(file);
        assert!(using(&list).is_empty());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn read_only_enumeration() {
        let c = capture();
        let snapshot = c.decode(1);
        assert_eq!(c.roots.len(), snapshot.roots.len());
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        for p in snapshot.ports() {
            assert!(!p.key.is_empty());
        }
    }
}
