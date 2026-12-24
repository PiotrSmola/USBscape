//! The USB tree in a terminal, on the same core as the app. Read-only.
use std::io::{self, Write};
use usb_core::{Advice, Capture, Hub, Port, Snapshot};

const HELP: &str = "usbscape-cli [tree | drives | advice | json] [--replay FILE]

  tree     controllers, sockets and devices (default)
  drives   mounted USB volumes
  advice   what to move where, and why
  json     raw capture, the same format as USBscape --record";

fn socket(p: &Port) -> String {
    let kind = match (p.usb4, p.type_c) {
        (true, _) => " USB4",
        (_, true) => " USB-C",
        _ => "",
    };
    format!("Port {}{kind}", p.number)
}
fn tree(out: &mut impl Write, hub: &Hub, indent: usize) -> io::Result<()> {
    for p in &hub.ports {
        write!(out, "{:indent$}{:<14}", "", socket(p))?;
        match (&p.device, p.error) {
            (Some(d), _) => {
                write!(out, "{}  {}", d.id.name, d.speed.label())?;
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
            "tree" | "drives" | "advice" | "json" if command.is_none() => command = Some(a),
            _ => return Err(format!("unknown argument {a}\n\n{HELP}").into()),
        }
    }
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
                    d.speed.label(),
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
