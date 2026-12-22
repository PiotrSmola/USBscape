//! Thunderbolt and USB4 routers. They form a tree of their own next to USB: a
//! dock is one router here, and the hubs inside it are USB devices as well.
//! Every system reports routers in its own way, `build` turns them into hubs.
use super::*;

/// Setup class that marks a router. USB devices never have it.
pub(crate) const CLASS: &str = "Thunderbolt";

#[derive(Clone, Debug, Default)]
pub(crate) struct Router {
    pub id: String,
    /// The router it is plugged into. None for the one inside the computer.
    pub parent: Option<String>,
    pub port: u32,
    pub name: String,
    pub maker: String,
    pub vid: u16,
    pub pid: u16,
    pub speed: Speed,
    /// Sockets known to exist, also while they are free.
    pub sockets: Vec<u32>,
}

/// A link of `lanes` lanes at `lane` Gb/s each.
pub(crate) fn link(lane: u32, lanes: u32) -> Speed {
    match lane.saturating_mul(lanes) {
        80.. => Speed::Octo,
        40.. => Speed::Quad,
        20.. => Speed::Dual,
        10.. => Speed::Plus,
        _ => Speed::Unknown,
    }
}

pub(crate) fn build(mut all: Vec<Router>) -> Vec<Hub> {
    all.sort_by(|a, b| (a.port, &a.id).cmp(&(b.port, &b.id)));
    let (roots, mut rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|r| r.parent.is_none());
    let mut hubs = Vec::new();
    for r in roots {
        let path = format!("thunderbolt/{}", r.id);
        let hub = hub(&r, path, &mut rest);
        // An empty one without known sockets would have nothing to show.
        if !hub.ports.is_empty() {
            hubs.push(hub)
        }
    }
    hubs
}
/// Takes the routers it uses out of `rest`, so a loop in the data cannot hang it.
fn hub(router: &Router, path: String, rest: &mut Vec<Router>) -> Hub {
    let mut sockets = router.sockets.clone();
    let mut inside = Vec::new();
    while let Some(i) = rest
        .iter()
        .position(|r| r.parent.as_ref() == Some(&router.id))
    {
        inside.push(rest.remove(i));
    }
    let mut taken = HashSet::new();
    for r in &mut inside {
        // Two devices cannot share a socket. Keep both if the numbers say so.
        while !taken.insert(r.port) {
            r.port += 1;
        }
        sockets.push(r.port)
    }
    sockets.sort_unstable();
    sockets.dedup();
    let ports = sockets
        .iter()
        .enumerate()
        .map(|(i, &socket)| {
            let key = format!("{path}#{socket}");
            let found = inside.iter().position(|r| r.port == socket);
            Port {
                key: key.clone(),
                number: i as u16 + 1,
                type_c: true,
                usb3: true,
                hub_path: path.clone(),
                device: found.map(|i| device(inside.remove(i), key, rest)),
                ..Default::default()
            }
        })
        .collect();
    Hub {
        name: router.name.clone(),
        path,
        ports,
        usb3: true,
        thunderbolt: true,
        ..Default::default()
    }
}
fn device(router: Router, path: String, rest: &mut Vec<Router>) -> Device {
    let inner = hub(&router, path, rest);
    Device {
        id: Identity {
            name: router.name,
            instance: router.id,
            manufacturer: router.maker.clone(),
            class: CLASS.into(),
            facts: Some(Details {
                manufacturer: router.maker,
                ..Default::default()
            }),
            ..Default::default()
        },
        vid: router.vid,
        pid: router.pid,
        speed: router.speed,
        // What it could do is not reported, so nothing is claimed.
        max_speed: router.speed,
        status: 1,
        hub: (!inner.ports.is_empty()).then_some(inner),
        ..Default::default()
    }
}

/// `/sys/bus/thunderbolt/devices`. A name is the domain and the route in hex:
/// `0-301` hangs on port 3 of the router that hangs on port 1 of `0-0`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn sysfs(dir: &std::path::Path) -> Vec<Router> {
    use std::fs;
    let mut all = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        // Retimers (`0-0:1.1`) and services (`0-1.0`) do not parse.
        let Some((domain, route)) = id.split_once('-') else {
            continue;
        };
        let (Ok(_), Ok(route)) = (domain.parse::<u32>(), u64::from_str_radix(route, 16)) else {
            continue;
        };
        let at = entry.path();
        let read = |key: &str| {
            let s = fs::read_to_string(at.join(key)).unwrap_or_default();
            s.trim().to_owned()
        };
        let hex = |key: &str| {
            u16::from_str_radix(read(key).trim_start_matches("0x"), 16).unwrap_or_default()
        };
        // "20.0 Gb/s" per lane. USB4 v2 may use three lanes one way, one back.
        let way = |speed: &str, lanes: &str| {
            let speed = read(speed);
            let lane = speed.split('.').next().and_then(|s| s.parse::<u32>().ok());
            lane.unwrap_or(0) * read(lanes).parse::<u32>().unwrap_or(1)
        };
        let total = way("rx_speed", "rx_lanes") + way("tx_speed", "tx_lanes");
        let name = read("device_name");
        let (mut port, mut parent) = (0, None);
        if route != 0 {
            let last = (0..8)
                .rev()
                .find(|i| route >> (i * 8) & 0xff != 0)
                .unwrap_or(0);
            port = (route >> (last * 8) & 0xff) as u32;
            parent = Some(format!("{domain}-{:x}", route & ((1 << (last * 8)) - 1)));
        }
        let host = match read("generation").as_str() {
            "4" => "USB4".to_owned(),
            "" => CLASS.to_owned(),
            n => format!("{CLASS} {n}"),
        };
        let sockets = fs::read_dir(&at).into_iter().flatten().flatten();
        all.push(Router {
            name: match (route, name.is_empty()) {
                (0, _) => host,
                (_, true) => CLASS.into(),
                _ => name,
            },
            maker: read("vendor_name"),
            vid: hex("vendor"),
            pid: hex("device"),
            speed: link(total / 2, 1),
            // Further routers only show what is plugged into them.
            sockets: sockets
                .filter(|_| route == 0)
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.strip_prefix("usb4_port")?.parse().ok()
                })
                .collect(),
            id,
            parent,
            port,
        });
    }
    all
}

/// One device node of the `USB4` enumerator of Windows 11.
#[cfg(any(windows, test))]
#[derive(Clone, Debug, Default)]
pub(crate) struct Node {
    pub instance: String,
    pub parent: String,
    pub name: String,
    /// Raw link speed and width, the codes of the USB4 lane adapter registers.
    pub speed: Option<u32>,
    pub width: Option<u32>,
}
#[cfg(any(windows, test))]
pub(crate) fn nodes(list: Vec<Node>) -> Vec<Router> {
    let hex = |s: &str, key: &str| {
        let at = s.find(key)? + key.len();
        u16::from_str_radix(s.get(at..at + 4)?, 16).ok()
    };
    list.into_iter()
        .filter_map(|n| {
            // Instance IDs are not case sensitive, and a parent may be spelled otherwise.
            let id = n.instance.to_ascii_uppercase();
            let root = id.starts_with(r"USB4\ROOT_DEVICE_ROUTER");
            if !root && !id.starts_with(r"USB4\VID_") {
                return None;
            }
            // "USB4 Router (1.0), Maker - Model"
            let (kind, label) = n.name.split_once(", ").unwrap_or((&n.name, ""));
            let v2 = kind.contains("(2.0)");
            let (maker, model) = [" - ", " – "]
                .iter()
                .find_map(|sep| label.split_once(sep))
                .unwrap_or(("", label));
            let lane = match n.speed {
                Some(8) => 10,
                Some(4) => 20,
                Some(2) => 40,
                _ => 0,
            };
            // Asymmetric links carry as much in total as two lanes each way.
            let lanes = match n.width {
                Some(1) => 1,
                Some(2 | 4 | 8) => 2,
                _ => 0,
            };
            Some(Router {
                name: match (root, model.is_empty()) {
                    (true, _) if v2 => "USB4 2.0".into(),
                    (true, _) => "USB4".into(),
                    (_, true) => CLASS.into(),
                    _ => model.trim().into(),
                },
                maker: maker.trim().into(),
                vid: hex(&id, "VID_").unwrap_or_default(),
                pid: hex(&id, "PID_").unwrap_or_default(),
                speed: link(lane, lanes),
                port: id
                    .rsplit('&')
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1),
                parent: (!root).then(|| n.parent.to_ascii_uppercase()),
                sockets: vec![],
                id,
            })
        })
        .collect()
}

/// `system_profiler SPThunderboltDataType -json`
#[cfg(any(target_os = "macos", test))]
pub(crate) fn profiler(all: &serde_json::Value) -> Vec<Router> {
    use serde_json::Value;
    fn say<'a>(v: &'a Value, key: &str) -> &'a str {
        v[key].as_str().unwrap_or_default().trim()
    }
    /// "Up to 40 Gb/s", older systems add the lanes: "Up to 20 Gb/s x2".
    fn rate(s: &str) -> Speed {
        let number = |s: &str| s.parse::<u32>().ok();
        let lane = s.split(' ').find_map(number).unwrap_or(0);
        let lanes = s.split(' ').find_map(|w| number(w.strip_prefix('x')?));
        link(lane, lanes.unwrap_or(1))
    }
    fn tags(v: &Value) -> Vec<&Value> {
        let all = v.as_object().into_iter().flatten();
        all.filter(|(k, _)| k.starts_with("receptacle_") && k.ends_with("_tag"))
            .map(|(_, v)| v)
            .collect()
    }
    fn walk(v: &Value, id: &str, out: &mut Vec<Router>) {
        let list = v["_items"].as_array().into_iter().flatten();
        // Sockets with something in them, in order. An item does not name its own.
        let busy: Vec<_> = tags(v)
            .into_iter()
            .filter(|t| say(t, "receptacle_status_key") == "receptacle_connected")
            .collect();
        for (i, item) in list.enumerate() {
            let socket = busy.get(i);
            let port = socket.and_then(|t| say(t, "receptacle_id_key").parse().ok());
            let own = item.as_object().into_iter().flatten();
            let speed = own
                .filter(|(k, _)| k.starts_with("receptacle_upstream"))
                .map(|(_, t)| t)
                .chain(socket.copied())
                .map(|t| rate(say(t, "current_speed_key")))
                .find(|s| *s != Speed::Unknown);
            let named = [say(item, "device_name_key"), say(item, "_name"), CLASS];
            let key = format!("{id}/{i}");
            out.push(Router {
                id: key.clone(),
                parent: Some(id.into()),
                port: port.unwrap_or(i as u32 + 1),
                name: named.into_iter().find(|s| !s.is_empty()).unwrap().into(),
                maker: say(item, "vendor_name_key").into(),
                speed: speed.unwrap_or_default(),
                ..Default::default()
            });
            walk(item, &key, out);
        }
    }
    let mut out = Vec::new();
    let buses = all["SPThunderboltDataType"].as_array();
    for (i, bus) in buses.into_iter().flatten().enumerate() {
        let id = i.to_string();
        let usb4 = say(bus, "_name").contains("usb4");
        out.push(Router {
            id: id.clone(),
            name: if usb4 { "USB4" } else { CLASS }.into(),
            sockets: tags(bus)
                .into_iter()
                .filter_map(|t| say(t, "receptacle_id_key").parse().ok())
                .collect(),
            ..Default::default()
        });
        walk(bus, &id, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn linux_routes_become_a_tree() {
        let dir = std::env::temp_dir().join(format!("usbscape-tb-{}", std::process::id()));
        let put = |id: &str, files: &[(&str, &str)]| {
            fs::create_dir_all(dir.join(id)).unwrap();
            for (name, text) in files {
                fs::write(dir.join(id).join(name), format!("{text}\n")).unwrap();
            }
        };
        put("domain0", &[]);
        put("0-0", &[("generation", "4"), ("device_name", "Laptop")]);
        for n in [1, 3] {
            fs::create_dir_all(dir.join(format!("0-0/usb4_port{n}"))).unwrap();
        }
        // Windows has no such file names, and never reads this folder.
        if cfg!(unix) {
            put("0-0:1.1", &[("vendor", "0x1")]);
        }
        let fast = [
            ("rx_speed", "20.0 Gb/s"),
            ("tx_speed", "20.0 Gb/s"),
            ("rx_lanes", "2"),
            ("tx_lanes", "2"),
        ];
        put("0-3", &fast);
        put(
            "0-3",
            &[
                ("device_name", "Dock"),
                ("vendor_name", "Maker"),
                ("vendor", "0x8086"),
                ("device", "0xb26"),
            ],
        );
        put("0-3.0", &[]);
        // Three lanes in, one out: as much in total as two each way.
        put(
            "0-103",
            &[
                ("rx_speed", "40.0 Gb/s"),
                ("tx_speed", "40.0 Gb/s"),
                ("rx_lanes", "3"),
                ("tx_lanes", "1"),
            ],
        );
        let hubs = build(sysfs(&dir));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(hubs.len(), 1);
        let host = &hubs[0];
        assert_eq!((host.name.as_str(), host.ports.len()), ("USB4", 2));
        assert!(host.thunderbolt && host.ports[0].device.is_none());
        let dock = host.ports[1].device.as_ref().unwrap();
        assert_eq!((dock.id.name.as_str(), dock.speed), ("Dock", Speed::Quad));
        assert_eq!(dock.hardware_id(), "8086:0B26");
        assert_eq!(dock.kind(), Kind::Hub);
        let far = dock.hub.as_ref().unwrap().ports[0].device.as_ref().unwrap();
        assert_eq!(far.speed, Speed::Octo);
    }
    #[test]
    fn windows_nodes_become_a_tree() {
        let root = r"USB4\ROOT_DEVICE_ROUTER&VID_8086&PID_463E\4&8469D8&0&0";
        let node = |instance: &str, parent: &str, name: &str, speed, width| Node {
            instance: instance.into(),
            parent: parent.into(),
            name: name.into(),
            speed,
            width,
        };
        let list = vec![
            node(
                root,
                r"PCI\VEN_8086&DEV_463E\3&11583659&0&6A",
                "USB4 Root Router (1.0)",
                None,
                None,
            ),
            node(r"USB4\VIRTUAL_POWER_PDO\4&8469D8&0&0", "", "", None, None),
            node(
                r"USB4\VID_1DA0&PID_9010\5&11B78259&0&1",
                r"USB4\ROOT_DEVICE_ROUTER&VID_8086&PID_463E\4&8469d8&0&0",
                "USB4 Router (1.0), Parade Technologies - PS9010",
                Some(4),
                Some(2),
            ),
        ];
        let hubs = build(nodes(list.clone()));
        assert_eq!((hubs.len(), hubs[0].ports.len()), (1, 1));
        let dock = hubs[0].ports[0].device.as_ref().unwrap();
        assert_eq!((dock.id.name.as_str(), dock.speed), ("PS9010", Speed::Quad));
        assert_eq!(dock.id.manufacturer, "Parade Technologies");
        assert_eq!(dock.hardware_id(), "1DA0:9010");
        // Codes nobody has described yet are no speed at all.
        let mut odd = list;
        (odd[2].speed, odd[2].width) = (Some(3), Some(9));
        let hubs = build(nodes(odd.clone()));
        assert_eq!(
            hubs[0].ports[0].device.as_ref().unwrap().speed,
            Speed::Unknown
        );
        // Nothing to show without a device: Windows does not list free sockets.
        odd.truncate(2);
        assert!(build(nodes(odd)).is_empty());
    }
    #[test]
    fn mac_report_becomes_a_tree() {
        let report = serde_json::json!({"SPThunderboltDataType": [
            {
                "_name": "thunderboltusb4_bus_0",
                "receptacle_1_tag": {
                    "current_speed_key": "Up to 40 Gb/s",
                    "receptacle_id_key": "1",
                    "receptacle_status_key": "receptacle_connected"
                },
                "_items": [{"_name": "Dock", "vendor_name_key": "Maker"}]
            },
            {
                "_name": "thunderboltusb4_bus_1",
                "receptacle_1_tag": {
                    "current_speed_key": "Up to 40 Gb/s",
                    "receptacle_id_key": "2",
                    "receptacle_status_key": "receptacle_no_devices_connected"
                }
            }
        ]});
        let hubs = build(profiler(&report));
        assert_eq!(hubs.len(), 2);
        let dock = hubs[0].ports[0].device.as_ref().unwrap();
        assert_eq!((dock.id.name.as_str(), dock.speed), ("Dock", Speed::Quad));
        assert!(hubs[1].ports[0].device.is_none());
        assert!(build(profiler(&serde_json::Value::Null)).is_empty());
    }
    #[test]
    fn devices_with_one_number_are_both_kept() {
        let r = |id: &str, parent: Option<&str>| Router {
            id: id.into(),
            parent: parent.map(Into::into),
            port: 1,
            sockets: vec![1],
            ..Default::default()
        };
        let hubs = build(vec![r("0", None), r("a", Some("0")), r("b", Some("0"))]);
        let found = hubs[0].ports.iter().filter(|p| p.device.is_some());
        assert_eq!(found.count(), 2);
    }
    #[test]
    fn loops_and_orphans_do_not_hang() {
        let r = |id: &str, parent: &str| Router {
            id: id.into(),
            parent: Some(parent.into()),
            ..Default::default()
        };
        assert!(build(vec![r("a", "b"), r("b", "a"), r("c", "c")]).is_empty());
    }
}
