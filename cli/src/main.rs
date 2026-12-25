//! The USB tree in a terminal, on the same core as the app. Read-only.
use std::io::{self, Write};
use usb_core::{Advice, Capture, Cause, Device, Grade, Health, Hub, Port, Snapshot, Unit};

const HELP: &str = "usbscape-cli [tree | drives | health | advice | json] [--replay FILE]

  tree     controllers, sockets and devices (default)
  drives   mounted USB volumes
  health   what disks report about their condition (SMART), as an administrator
  advice   what to move where, and why
  json     raw capture, the same format as USBscape --record";

fn socket(p: &Port) -> String {
    if p.slot() {
        return format!("Slot {}", p.number);
    }
    let kind = match (p.usb4, p.type_c) {
        (true, _) => " USB4",
        (_, true) => " USB-C",
        _ => "",
    };
    format!("Port {}{kind}", p.number)
}
/// The speed of a link, or what is known in its place.
fn link(d: &Device) -> String {
    match &d.id.card {
        Some(c) => format!("{} {}", c.kind, c.class).trim_end().into(),
        None if d.empty() => format!("{}  no card", d.speed.label()),
        None => d.speed.label().into(),
    }
}
fn tree(out: &mut impl Write, hub: &Hub, indent: usize) -> io::Result<()> {
    for p in &hub.ports {
        write!(out, "{:indent$}{:<14}", "", socket(p))?;
        match (&p.device, p.error) {
            (Some(d), _) => {
                write!(out, "{}  {}", d.id.name, link(d))?;
                if d.limited() {
                    write!(out, "  (can do {})", d.max_speed.label())?;
                }
                if d.failed() {
                    write!(out, "  problem {}", d.id.problem)?;
                }
                for v in &d.id.volumes {
                    write!(out, "  {}", v.drive)?;
                }
                writeln!(out, "  [{}]", d.hardware_id())?;
                if let Some(h) = &d.hub {
                    tree(out, h, indent + 4)?;
                }
            }
            (None, Some(e)) => writeln!(out, "unavailable ({e})")?,
            (None, None) => writeln!(out, "free{}", if p.usb3 { ", USB 3" } else { "" })?,
        }
    }
    Ok(())
}
fn place(s: &Snapshot, key: &str) -> String {
    s.find(key).map_or_else(
        || key.into(),
        |p| {
            let name = p.device.as_ref().map(|d| d.id.name.as_str());
            match name {
                Some(n) => format!("{n} ({})", socket(p)),
                None => socket(p),
            }
        },
    )
}
fn health(out: &mut impl Write, s: &Snapshot) -> io::Result<()> {
    let mut any = false;
    for d in s.ports().iter().filter_map(|p| p.device.as_ref()) {
        let mut disks = d.id.disks.clone();
        disks.sort_unstable();
        disks.dedup();
        for n in disks {
            any = true;
            write!(out, "{}  [{}]  ", d.id.name, d.hardware_id())?;
            match usb_core::health(n, d.vid, d.pid) {
                Ok(h) => condition(out, &h)?,
                Err(e) => writeln!(out, "{}", refusal(&e))?,
            }
        }
    }
    if !any {
        writeln!(out, "No USB disk found.")?;
    }
    Ok(())
}
fn refusal(e: &Cause) -> String {
    match e {
        Cause::Stick => "sticks and cards keep no record of their condition",
        Cause::Rights if cfg!(windows) => "run this in a terminal opened as an administrator",
        Cause::Rights => "run this with sudo",
        Cause::Refused => "refused",
        Cause::Silent => "the USB chip does not pass the question on",
        Cause::Off => "SMART is turned off in this disk",
        Cause::Gone => "unplugged",
        Cause::System(s) => s,
    }
    .into()
}
fn condition(out: &mut impl Write, h: &Health) -> io::Result<()> {
    let grade = match h.grade() {
        Grade::Good => "good",
        Grade::Caution => "needs attention",
        Grade::Bad => "failing, copy your files",
    };
    writeln!(out, "{grade}")?;
    writeln!(out, "  {}  {}  {}", h.model, h.firmware, h.serial)?;
    if let Some(n) = h.life {
        writeln!(out, "  {n}% of its life left")?;
    }
    for r in h.reasons() {
        writeln!(out, "  ! {r:?}")?;
    }
    for a in &h.attributes {
        let name = usb_core::attribute(a.id, h.nvme)[0];
        write!(out, "  {:02X}  {name:<34}", a.id)?;
        if !h.nvme {
            write!(out, "{:>4}{:>4}{:>4}  ", a.now, a.worst, a.limit)?;
        }
        match h.measure(a) {
            (n, Unit::Count) => writeln!(out, "{n}"),
            (n, Unit::Percent) => writeln!(out, "{n}%"),
            (n, Unit::Celsius) => writeln!(out, "{n} °C"),
            (n, Unit::Minutes) => writeln!(out, "{n} min"),
            (n, Unit::Bytes) => writeln!(out, "{:.2} TB", n as f64 / 1e12),
        }?;
    }
    Ok(())
}
fn advice(out: &mut impl Write, s: &Snapshot) -> io::Result<()> {
    let list = s.advice(|k| {
        let facts = s.find(k)?.device.as_ref()?.id.facts.clone();
        facts.and_then(|f| f.power_ma)
    });
    if list.is_empty() {
        return writeln!(out, "Every device runs as fast as it can.");
    }
    for a in list {
        let who = place(s, a.subject());
        match &a {
            Advice::Move { to, speed, .. } => {
                writeln!(out, "{who}: move to {} for {}", place(s, to), speed.label())
            }
            Advice::Swap { with, speed, .. } => {
                writeln!(
                    out,
                    "{who}: swap with {} for {}",
                    place(s, with),
                    speed.label()
                )
            }
            Advice::Cable { .. } => {
                writeln!(out, "{who}: the port is fast enough, try another cable")
            }
            Advice::Unsure { .. } => {
                writeln!(out, "{who}: try another cable first, then another port")
            }
            Advice::NoFasterPort { .. } => writeln!(out, "{who}: no faster free port found"),
            Advice::Power {
                used, budget, hub, ..
            } => writeln!(
                out,
                "{}: {used} mA requested, {budget} mA available; move {who} elsewhere",
                place(s, hub)
            ),
        }?;
    }
    Ok(())
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (mut command, mut replay) = (None, None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--replay" => replay = Some(args.next().ok_or("--replay needs a file")?),
            "-h" | "--help" | "help" => {
                println!("{HELP}");
                return Ok(());
            }
            "tree" | "drives" | "health" | "advice" | "json" if command.is_none() => {
                command = Some(a)
            }
            _ => return Err(format!("unknown argument {a}\n\n{HELP}").into()),
        }
    }
    let recorded = replay.is_some();
    let capture: Capture = match replay {
        Some(path) => serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?,
        None => usb_core::capture(),
    };
    for w in &capture.warnings {
        eprintln!("warning: {w}");
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    let s = capture.decode(1);
    match command.as_deref().unwrap_or("tree") {
        "json" => {
            serde_json::to_writer_pretty(&mut out, &capture)?;
            writeln!(out)?;
        }
        "drives" => {
            for (p, d, v) in s.volumes() {
                let (free, total) = (v.free as f64 / 1e9, v.total as f64 / 1e9);
                let used = 100. - 100. * free / total.max(0.001);
                writeln!(
                    out,
                    "{}  {}  {}  {free:.1} of {total:.1} GB free, {used:.0}% used  {}  {}",
                    v.drive,
                    d.id.name,
                    v.fs,
                    link(d),
                    socket(p)
                )?;
            }
            for (p, d) in s
                .ports()
                .iter()
                .filter_map(|p| Some((p, p.device.as_ref()?)))
            {
                for part in &d.id.parts {
                    let fs = if part.fs.is_empty() { "?" } else { &part.fs };
                    let size = part.size as f64 / 1e9;
                    writeln!(
                        out,
                        "-  {}  {fs}  {size:.1} GB, not opened  {}",
                        d.id.name,
                        socket(p)
                    )?;
                }
            }
        }
        // A recording has no disks to ask.
        "health" if recorded => return Err("health needs the real disks, not a file".into()),
        "health" => health(&mut out, &s)?,
        "advice" => advice(&mut out, &s)?,
        _ => {
            for h in &s.roots {
                writeln!(out, "{}", h.name)?;
                tree(&mut out, h, 2)?;
            }
        }
    }
    out.flush()?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        // A closed pipe (`| head`) is not an error worth reporting.
        let broken = e
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe);
        if !broken {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
