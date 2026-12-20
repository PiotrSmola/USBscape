//! An opt-in capture for UI exploration. Fictitious volumes have no device
//! identifiers accepted by any platform and the replay path disables all I/O.
use usb_core::*;
pub fn capture() -> Capture {
    use Speed::*;
    let hub = |name: &str, n: u16| Hub {
        name: name.into(),
        path: name.into(),
        usb3: true,
        ports: (1..=n)
            .map(|number| Port {
                key: format!("{name}#{number}"),
                hub_path: name.into(),
                number,
                usb3: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let dev = |name: &str, speed| Device {
        id: Identity {
            name: name.into(),
            instance: format!("demo-{name}"),
            ..Default::default()
        },
        speed,
        max_speed: speed,
        status: 1,
        vid: 0x1234,
        pid: 1,
        ..Default::default()
    };
    let disk = |name: &str, drive: &str, speed, total| {
        let mut d = dev(name, speed);
        d.class = 8;
        d.id.volumes.push(Volume {
            drive: drive.into(),
            guid: format!("demo-{drive}"),
            fs: "exFAT".into(),
            total,
            free: total / 2,
            sector: 512,
            ..Default::default()
        });
        d
    };
    let mut hub1 = hub("USB 3.2 · xHCI", 6);
    hub1.ports[0].device = Some(dev("Wireless mouse", Full));
    hub1.ports[1].device = Some(dev("Keyboard", Full));
    let mut flash = disk("Flash Drive 64 GB", "E:", High, 64_000_000_000);
    flash.max_speed = Super;
    hub1.ports[2].device = Some(flash);
    let mut sub = hub("USB Hub", 4);
    sub.ports[0].device = Some(dev("HD Camera", High));
    sub.ports[1].device = Some(dev("ST-Link · COM5", Full));
    let mut hd = dev("USB 3 Hub", Super);
    hd.hub = Some(sub);
    hub1.ports[3].device = Some(hd);
    let mut hub2 = hub("USB-C · xHCI", 2);
    hub2.ports[0].type_c = true;
    hub2.ports[1].type_c = true;
    hub2.ports[0].device = Some(disk("SSD 1 TB", "F:", Plus, 1_000_000_000_000));
    hub2.ports[1].device = Some(dev("Dock", Plus));
    Capture {
        native: vec![hub1, hub2],
        ..Default::default()
    }
}
