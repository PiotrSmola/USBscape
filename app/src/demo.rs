//! Sample data for `--demo`: a computer, history and simulated tests. Nothing
//! here can reach real hardware, and nothing is saved.
use crate::*;
use disk_bench::{MIB, Metric, Phase, Report};
use storage::{Cable, Change, Event};
use usb_core::*;
use worker::{Mail, Msg};

pub fn capture(pl: bool) -> Capture {
    use Speed::*;
    let l = Lang(pl);
    let hub = |name: &str, id: &str, n: u16| Hub {
        name: name.into(),
        path: id.into(),
        usb3: true,
        ports: (1..=n)
            .map(|number| Port {
                key: format!("{id}#USB({number})"),
                hub_path: id.into(),
                number,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let dev = |name: &str, id: u16, speed, codes: &[[u8; 3]], draw: u16| Device {
        id: Identity {
            name: name.into(),
            instance: format!("USB\\DEMO\\{id:04X}"),
            manufacturer: "Example".into(),
            codes: codes.to_vec(),
            facts: Some(Details {
                power_ma: Some(draw),
                serial: format!("DEMO{id:04X}"),
                ..Default::default()
            }),
            ..Default::default()
        },
        speed,
        max_speed: speed,
        status: 1,
        vid: 0x1234,
        pid: id,
        ..Default::default()
    };
    let disk = |name: &str, id, drive: &str, speed, total: u64, free, draw| {
        let mut d = dev(name, id, speed, &[[8, 6, 80]], draw);
        d.id.disks.push(id.into());
        d.id.volumes.push(Volume {
            drive: drive.into(),
            disk: id.into(),
            guid: format!("demo-{drive}"),
            fs: "exFAT".into(),
            total,
            free,
            sector: 512,
            ..Default::default()
        });
        d
    };
    let mut a = hub(
        "Intel(R) USB 3.20 eXtensible Host Controller - 1.20 (Microsoft)",
        "PCI1",
        6,
    );
    for i in [3, 4, 5] {
        a.ports[i].usb3 = true;
    }
    let mouse = l.t("Wireless mouse", "Mysz bezprzewodowa");
    a.ports[0].device = Some(dev(mouse, 1, Full, &[[3, 1, 2]], 100));
    let keys = l.t("Keyboard", "Klawiatura");
    a.ports[1].device = Some(dev(keys, 2, Full, &[[3, 1, 1]], 100));
    let mut flash = disk(
        l.t("USB stick 64 GB", "Pendrive 64 GB"),
        3,
        "E:",
        High,
        64_000_000_000,
        31_000_000_000,
        300,
    );
    flash.max_speed = Super;
    a.ports[2].device = Some(flash);
    let mut inner = hub("USB Hub", "PCI1#USB(4)", 4);
    inner.bus_powered = true;
    let cam = l.t("Webcam", "Kamera internetowa");
    inner.ports[0].device = Some(dev(cam, 4, High, &[[14, 1, 0], [1, 1, 0]], 500));
    let mut link = dev("ST-Link", 5, Full, &[[255, 255, 255]], 100);
    link.id
        .interfaces
        .push("Ports · STMicroelectronics Virtual COM Port (COM5)".into());
    inner.ports[1].device = Some(link);
    let mut h = dev("Hub USB 3", 6, Super, &[[9, 0, 0]], 0);
    h.hub = Some(inner);
    a.ports[3].device = Some(h);
    let mut b = hub(
        "AMD USB 3.10 eXtensible Host Controller - 1.10 (Microsoft)",
        "PCI2",
        2,
    );
    for p in &mut b.ports {
        (p.type_c, p.usb3) = (true, true);
    }
    let ssd = l.t("SSD drive 1 TB", "Dysk SSD 1 TB");
    b.ports[0].device = Some(disk(
        ssd,
        7,
        "F:",
        Plus,
        1_000_000_000_000,
        412_000_000_000,
        896,
    ));
    let mut dock = dev(
        l.t("Docking station", "Stacja dokująca"),
        8,
        Plus,
        &[[9, 0, 0]],
        0,
    );
    let mut inner = hub("Dock", "PCI2#USB(2)", 3);
    let net = l.t("Network adapter", "Karta sieciowa");
    inner.ports[0].device = Some(dev(net, 9, Super, &[[2, 13, 0]], 240));
    let sound = l.t("Headset", "Słuchawki");
    inner.ports[1].device = Some(dev(sound, 10, Full, &[[1, 1, 0]], 100));
    let card = l.t("USB audio interface", "Interfejs audio USB");
    let ends = [[1, 1, 0], [1, 2, 0]];
    inner.ports[2].device = Some(dev(card, 11, High, &ends, 480));
    dock.hub = Some(inner);
    b.ports[1].device = Some(dock);
    // A card in the slot of the computer itself, which is no USB device.
    let mut slot = hub("Memory card", "cards", 1);
    slot.usb3 = false;
    slot.ports[0].key = "cards#1".into();
    let name = l.t("SD card 128 GB", "Karta SD 128 GB");
    let mut card = disk(name, 12, "G:", Unknown, 128_000_000_000, 71_500_000_000, 0);
    card.id.volumes[0].label = l.t("CAMERA", "APARAT").into();
    card.id.class = "Memory card".into();
    (card.vid, card.pid) = (0, 0);
    card.id.facts = Some(Details {
        serial: "1A2B3C4D".into(),
        ..Default::default()
    });
    card.id.card = Some(Card {
        kind: "SDXC".into(),
        class: "V30 A2".into(),
        made: "03/2026".into(),
    });
    slot.ports[0].device = Some(card);
    Capture {
        native: vec![a, b, slot],
        ..Default::default()
    }
}
/// The stick is number 3, every other disk answers when it may.
pub fn health(disk: u32, consent: bool) -> health::Answer {
    std::thread::sleep(Duration::from_millis(if consent { 700 } else { 0 }));
    match disk {
        3 => Err(Cause::Stick),
        _ if !consent => Err(Cause::Rights),
        _ => Ok(solid()),
    }
}
fn solid() -> Health {
    let values = [
        0, 38, 100, 10, 3, 9_412_006, 7_265_625, 81_402_117, 64_880_310, 412, 236, 1_184, 9, 0, 14,
    ];
    let row = |(id, raw)| Attribute {
        id,
        raw,
        ..Default::default()
    };
    Health {
        model: "Example NVMe 1TB".into(),
        serial: "S4DEMO0N1184".into(),
        firmware: "4B2QEXM7".into(),
        nvme: true,
        turns: Some(1),
        temperature: Some(38),
        hot: Some(82),
        hours: Some(1_184),
        starts: Some(236),
        written: Some(7_265_625 * 512_000),
        read: Some(9_412_006 * 512_000),
        life: Some(97),
        attributes: (1..).zip(values).map(row).collect(),
        ..Default::default()
    }
}
/// A magnetic disk that has seen better days.
#[cfg(test)]
pub fn worn() -> Health {
    let rows = [
        (0x01, 0x2f, 200, 200, 51, 3),
        (0x03, 0x27, 173, 170, 21, 2_333),
        (0x04, 0x32, 99, 99, 0, 1_902),
        (0x05, 0x33, 188, 188, 140, 96),
        (0x07, 0x2e, 200, 200, 0, 0),
        (0x09, 0x32, 64, 64, 0, 26_711),
        (0x0a, 0x32, 100, 100, 0, 0),
        (0x0c, 0x32, 99, 99, 0, 1_640),
        (0xc0, 0x32, 200, 200, 0, 71),
        (0xc1, 0x32, 161, 161, 0, 118_204),
        (0xc2, 0x22, 104, 91, 0, 0x0034_000d_0027),
        (0xc4, 0x32, 180, 180, 0, 20),
        (0xc5, 0x32, 200, 200, 0, 11),
        (0xc6, 0x30, 200, 200, 0, 2),
        (0xc7, 0x32, 200, 200, 0, 0),
        (0xc8, 0x08, 200, 200, 0, 4),
    ];
    let row = |&(id, flags, now, worst, limit, raw): &(u8, u16, u8, u8, u8, u64)| Attribute {
        id,
        flags,
        now,
        worst,
        limit,
        raw,
    };
    Health {
        model: "Example 2.5\" HDD 1TB".into(),
        serial: "WX61DEMO5400".into(),
        firmware: "01.01A01".into(),
        turns: Some(5_400),
        temperature: Some(39),
        hours: Some(26_711),
        starts: Some(1_640),
        failing: Some(false),
        attributes: rows.iter().map(row).collect(),
        ..Default::default()
    }
}
/// One device of every kind, for tests of the pictures and words.
#[cfg(test)]
pub fn gallery(pl: bool) -> Capture {
    let mut c = capture(pl);
    let mut hub = c.native.remove(1);
    let like = hub.ports[0].device.clone().unwrap();
    let kinds: [(&str, u16, &[[u8; 3]]); 14] = [
        ("Archer T3U Wireless", 0, &[[255, 255, 255]]),
        ("Scarlett 2i2", 0, &[[1, 1, 0]]),
        ("USB Speakers", 0, &[[1, 1, 0]]),
        ("MIDI Keys", 0, &[[1, 3, 0]]),
        ("HDMI Capture", 0, &[[14, 1, 0]]),
        ("Flatbed Scanner", 0, &[[255, 0, 0]]),
        ("Pen", 0x056a, &[[3, 1, 2]]),
        ("DisplayLink Dock", 0x17e9, &[[255, 0, 0]]),
        ("Security Key", 0, &[[3, 0, 0]]),
        ("MYSTIC LIGHT", 0, &[[3, 0, 0]]),
        ("USB 3.0 Card Reader", 0, &[[8, 6, 80]]),
        ("Bluetooth Radio", 0, &[[0xe0, 1, 1]]),
        ("Desk Microphone", 0, &[[1, 1, 0]]),
        ("Printer", 0, &[[7, 1, 2]]),
    ];
    let slot = hub.ports[0].clone();
    hub.ports.clear();
    for ((name, vid, codes), n) in kinds.into_iter().zip(1..) {
        let mut d = like.clone();
        d.id.volumes.clear();
        d.id.disks.clear();
        (d.id.name, d.id.codes, d.vid) = (name.into(), codes.to_vec(), vid);
        d.id.instance = format!("GALLERY{n}");
        if name.contains("Wireless") {
            d.id.interfaces.push("Net · wlan0".into())
        }
        if name.contains("Card") {
            d.class = 8;
            d.id.empty.push("H:".into())
        }
        hub.ports.push(Port {
            key: format!("PCI2#USB({n})"),
            number: n,
            device: Some(d),
            ..slot.clone()
        });
    }
    c.native = vec![hub];
    c
}
/// A computer with one Thunderbolt dock, for tests of the picture.
#[cfg(test)]
pub fn thunderbolt(pl: bool) -> Capture {
    let mut c = capture(pl);
    let path = "thunderbolt/0-0";
    let port = |number: u16| Port {
        key: format!("{path}#{number}"),
        hub_path: path.into(),
        number,
        type_c: true,
        usb3: true,
        ..Default::default()
    };
    let mut hub = Hub {
        name: "USB4".into(),
        path: path.into(),
        ports: vec![port(1), port(2)],
        thunderbolt: true,
        ..Default::default()
    };
    let name = Lang(pl).t("Thunderbolt dock", "Stacja Thunderbolt");
    hub.ports[0].device = Some(Device {
        id: Identity {
            name: name.into(),
            instance: "0-1".into(),
            class: "Thunderbolt".into(),
            ..Default::default()
        },
        speed: Speed::Quad,
        max_speed: Speed::Quad,
        status: 1,
        ..Default::default()
    });
    c.native.push(hub);
    c
}
fn metrics(read: f64, write: f64, small: f64) -> Vec<Metric> {
    [
        (false, MIB as u32, 8, read),
        (true, MIB as u32, 8, write),
        (false, 4096, 32, read * small),
        (true, 4096, 32, write * small * 1.2),
    ]
    .into_iter()
    .map(|(write, block, queue, mbs)| Metric {
        write,
        block,
        queue,
        mbs,
        iops: mbs * 1e6 / f64::from(block),
        min: mbs * 0.97,
        max: mbs * 1.02,
    })
    .collect()
}
fn wave(t: f32, base: f32) -> f32 {
    base * (1. + 0.006 * (t * 1.9).sin() + 0.004 * (t * 5.3).cos())
}
fn endurance() -> Vec<Sample> {
    (1..=360)
        .map(|i| {
            let second = i as f32 * 0.25;
            let mbs = match second {
                s if s < 1. => 650. + 280. * s,
                s if s < 40. => wave(s, 950.),
                s => wave(s, 420.),
            };
            Sample {
                second,
                mbs,
                write: true,
            }
        })
        .collect()
}
/// Fill history, the connection log and labels.
pub fn furnish(app: &mut App) {
    let l = app.lang;
    let now = storage::now();
    let snap = app.snap.clone();
    let device = |i: usize| {
        snap.volumes()
            .get(i)
            .map(|v| (v.1.key(), v.1.id.name.clone()))
    };
    let (Some(stick), Some(ssd)) = (device(0), device(1)) else {
        return;
    };
    for (key, name) in [
        ("PCI1#USB(1)", l.t("back", "tył")),
        ("PCI1#USB(2)", l.t("back", "tył")),
        ("PCI1#USB(3)", l.t("front", "przód")),
        ("PCI1#USB(4)", l.t("back", "tył")),
        ("PCI2#USB(1)", l.t("left", "lewy")),
        ("PCI2#USB(2)", l.t("right", "prawy")),
    ] {
        let label = Label {
            name: name.into(),
            ..Default::default()
        };
        app.labels.insert(key.into(), label);
    }
    let hour = 3_600_000;
    let test = |ago: u64, d: &(String, String), port: &str, speed, r, w, small, profile| Record {
        timestamp: now - ago,
        name: d.1.clone(),
        device: d.0.clone(),
        port: port.into(),
        speed,
        result: Report {
            profile,
            bytes: 1024 * MIB,
            metrics: metrics(r, w, small),
            samples: if profile == Profile::Endurance {
                endurance()
            } else {
                vec![]
            },
        },
    };
    use {Profile::*, Speed::*};
    app.history = vec![
        test(
            hour / 2,
            &ssd,
            "PCI2#USB(1)",
            Plus,
            1012.,
            948.,
            0.24,
            Endurance,
        ),
        test(
            5 * hour,
            &stick,
            "PCI1#USB(3)",
            High,
            38.4,
            21.7,
            0.09,
            Quick,
        ),
        test(
            28 * hour,
            &ssd,
            "PCI1#USB(4)",
            Super,
            431.,
            402.,
            0.3,
            Standard,
        ),
        test(
            50 * hour,
            &ssd,
            "PCI1#USB(3)",
            High,
            41.2,
            38.6,
            0.5,
            Standard,
        ),
        test(
            75 * hour,
            &stick,
            "PCI1#USB(5)",
            Super,
            148.,
            62.5,
            0.06,
            Standard,
        ),
    ];
    let log = |min: u64, d: &(String, String), port: &str, change, speed| Event {
        timestamp: now - min * 60_000,
        change,
        device: d.0.clone(),
        name: d.1.clone(),
        port: port.into(),
        speed,
        failed: false,
    };
    app.log.clear();
    for i in 0..6 {
        let at = 4 + i * 9;
        app.log
            .push(log(at, &stick, "PCI1#USB(3)", Change::Connected, High));
        app.log.push(log(
            at + 1,
            &stick,
            "PCI1#USB(3)",
            Change::Disconnected,
            High,
        ));
    }
    app.log
        .push(log(95, &ssd, "PCI2#USB(1)", Change::Changed, Plus));
    app.log
        .push(log(96, &ssd, "PCI2#USB(1)", Change::Connected, Super));
    let cable = |ago, label: &str, speed, read, write| Cable {
        timestamp: now - ago,
        label: label.into(),
        device: ssd.0.clone(),
        name: ssd.1.clone(),
        port: "PCI2#USB(1)".into(),
        speed,
        max_speed: Plus,
        read: Some(read),
        write: Some(write),
    };
    app.cables = vec![
        cable(hour, l.t("From the box", "Z pudełka"), Plus, 1012., 948.),
        cable(
            hour + 90_000,
            l.t("From the phone", "Od telefonu"),
            High,
            41.2,
            38.6,
        ),
    ];
}
/// A test with made-up numbers that behaves like a real one.
pub fn measure(mut t: TestTarget, stop: &AtomicBool, mail: &Mail) {
    let limit = t.record.speed.reference_mbs() as f32 * 0.93;
    let steps = 48;
    let mut samples = Vec::new();
    for i in 1..=steps {
        std::thread::sleep(Duration::from_millis(90));
        if stop.load(Ordering::Relaxed) {
            mail.send(Msg::Finished(Err(Failure::Cancelled)));
            return;
        }
        let write = i <= steps / 2;
        let second = i as f32 * 0.25;
        let sample = Sample {
            second,
            mbs: wave(second, if write { limit * 0.94 } else { limit }),
            write,
        };
        samples.push(sample.clone());
        mail.send(Msg::Progress(Progress {
            phase: if write { Phase::Write } else { Phase::Read },
            block: MIB as u32,
            queue: 8,
            fraction: i as f32 / steps as f32,
            sample: Some(sample),
        }));
    }
    t.record.timestamp = storage::now();
    t.record.result.metrics = metrics(limit.into(), f64::from(limit) * 0.94, 0.24);
    t.record.result.samples = samples;
    mail.send(Msg::Finished(Ok(t.record)));
}
