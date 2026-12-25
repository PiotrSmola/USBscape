//! What a disk reports about its own condition (SMART), asked through the chip
//! that connects it to USB. Only reads: nothing on the disk or in its settings
//! changes.
use super::word;
use serde::{Deserialize, Serialize};

/// Why there is nothing to show.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Cause {
    /// A stick or a card. Those keep no such record.
    Stick,
    /// Only an administrator may ask.
    Rights,
    /// The administrator's consent was refused.
    Refused,
    /// The chip between USB and the disk does not pass the question on.
    Silent,
    /// The record is turned off inside the disk.
    Off,
    /// Unplugged meanwhile.
    Gone,
    System(String),
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Attribute {
    pub id: u8,
    pub flags: u16,
    /// Points from the maker, higher is better.
    pub now: u8,
    pub worst: u8,
    /// Points at which the disk counts as failing. Zero means never.
    pub limit: u8,
    pub raw: u64,
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Health {
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub nvme: bool,
    /// Turns per minute, 1 for a disk without moving parts.
    pub turns: Option<u16>,
    pub temperature: Option<i16>,
    /// The disk calls this temperature too hot.
    pub hot: Option<i16>,
    pub hours: Option<u64>,
    pub starts: Option<u64>,
    /// Bytes over the whole life.
    pub written: Option<u64>,
    pub read: Option<u64>,
    /// Percent of the planned life that is left.
    pub life: Option<u8>,
    /// What the disk answers when asked whether it is about to fail.
    pub failing: Option<bool>,
    /// The warning bits of an NVMe disk.
    pub warning: u8,
    pub attributes: Vec<Attribute>,
}
/// What the count of an attribute stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Count,
    Percent,
    Celsius,
    Minutes,
    Bytes,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Grade {
    #[default]
    Good,
    Caution,
    Bad,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reason {
    /// The disk itself predicts a failure.
    Failing,
    /// This attribute fell to its limit.
    Below(u8),
    /// The spare blocks are nearly gone.
    Spare,
    /// No longer writes.
    ReadOnly,
    /// Internal errors have made it unreliable.
    Unreliable,
    /// Percent of life that is left.
    Worn(u8),
    /// Sectors that were given up and replaced.
    Moved(u64),
    /// Sectors that cannot be read reliably.
    Pending(u64),
    Unreadable(u64),
    Hot(i16),
}
impl Reason {
    pub fn grade(&self) -> Grade {
        match self {
            Self::Failing | Self::Spare | Self::ReadOnly | Self::Unreliable | Self::Worn(0) => {
                Grade::Bad
            }
            _ => Grade::Caution,
        }
    }
}
impl Health {
    pub fn solid(&self) -> bool {
        self.nvme || self.turns == Some(1)
    }
    pub fn attribute(&self, id: u8) -> Option<&Attribute> {
        self.attributes.iter().find(|a| a.id == id)
    }
    /// The count of an attribute in a form that means something.
    pub fn measure(&self, a: &Attribute) -> (u64, Unit) {
        match (self.nvme, a.id) {
            (true, 2) => (a.raw, Unit::Celsius),
            (true, 3..=5) => (a.raw, Unit::Percent),
            (true, 6 | 7) => (a.raw.saturating_mul(512_000), Unit::Bytes),
            (true, 10) => (a.raw, Unit::Minutes),
            // The upper bytes hold the lowest and highest one ever.
            (false, 0xbe | 0xc2) if small(a.raw & 0xff).is_some() => (a.raw & 0xff, Unit::Celsius),
            _ => (a.raw, Unit::Count),
        }
    }
    /// What speaks against the disk, the worst first.
    pub fn reasons(&self) -> Vec<Reason> {
        let mut all = Vec::new();
        if self.failing == Some(true) {
            all.push(Reason::Failing)
        }
        let bit = |n: u8| self.warning & 1 << n != 0;
        for (on, reason) in [
            (bit(3), Reason::ReadOnly),
            (bit(2), Reason::Unreliable),
            (bit(0), Reason::Spare),
        ] {
            all.extend(on.then_some(reason))
        }
        if !self.nvme {
            let below = |a: &&Attribute| a.limit > 0 && a.now > 0 && a.now <= a.limit;
            for a in self.attributes.iter().filter(below) {
                // Attributes without the first flag only tell about age.
                let early = a.flags & 1 != 0 && !all.contains(&Reason::Failing);
                all.push(if early {
                    Reason::Failing
                } else {
                    Reason::Below(a.id)
                })
            }
        }
        if let Some(n) = self.life.filter(|n| *n <= 10) {
            all.push(Reason::Worn(n))
        }
        // Flash moves blocks around all the time, magnetic disks must not.
        if !self.solid() {
            let count = |id| self.attribute(id).map_or(0, |a| a.raw & 0xffff);
            for (id, reason) in [
                (0xc5, Reason::Pending as fn(u64) -> Reason),
                (0xc6, Reason::Unreadable),
                (0x05, Reason::Moved),
            ] {
                all.extend(Some(count(id)).filter(|n| *n > 0).map(reason))
            }
        }
        let limit = self.hot.unwrap_or(if self.solid() { 70 } else { 55 });
        if let Some(t) = self.temperature.filter(|t| *t >= limit || bit(1)) {
            all.push(Reason::Hot(t))
        }
        all.sort_by_key(|r| std::cmp::Reverse(r.grade()));
        all.dedup();
        all
    }
    pub fn grade(&self) -> Grade {
        let all = self.reasons();
        all.iter().map(Reason::grade).max().unwrap_or_default()
    }
}

pub(crate) enum Data<'a> {
    None,
    In(&'a mut [u8]),
    Out(&'a [u8]),
}
/// The answer to a SCSI command.
#[derive(Default)]
pub(crate) struct Reply {
    pub good: bool,
    pub sense: Vec<u8>,
}
/// Something that takes SCSI commands to the disk.
pub(crate) trait Line {
    fn send(&mut self, command: &[u8], data: Data) -> Result<Reply, Cause>;
}
/// The chips that have a way of their own to talk to an NVMe disk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Chip {
    Asmedia,
    Jmicron,
    Realtek,
}
/// The chip behind a USB identity, and whether it is known to hold NVMe disks.
fn chip(vid: u16, pid: u16) -> Option<(Chip, bool)> {
    use Chip::*;
    let sure = match (vid, pid) {
        (0x174c, 0x2362 | 0x2364)
        | (0x0411, 0x039d)
        | (0x04e8, 0x4001 | 0x61fb | 0x61fd)
        | (0x0781, 0x55ae)
        | (0x0b05, 0x1932)
        | (0x0bc2, 0xaa1a)
        | (0x1058, 0x266e) => Some(Asmedia),
        (0x152d, 0x0583 | 0xa583 | 0xb581) | (0x30de, 0x1000) => Some(Jmicron),
        (0x0bda, 0x9210 | 0x9211 | 0x9220) | (0x2eb9, 0x9211) | (0x1de1, 0xe101) => Some(Realtek),
        _ => None,
    };
    let maybe = match vid {
        // Disks of these brands mostly carry a chip from ASMedia.
        0x174c | 0x04e8 | 0x0781 | 0x1058 | 0x0bc2 | 0x0b05 => Some(Asmedia),
        0x0bda => Some(Realtek),
        // To other chips from JMicron the same command means a reset.
        _ => None,
    };
    sure.map(|c| (c, true)).or(maybe.map(|c| (c, false)))
}
/// Everything the disk tells. The USB identity picks the language of its chip.
pub(crate) fn read(line: &mut dyn Line, vid: u16, pid: u16) -> Result<Health, Cause> {
    let chip = chip(vid, pid);
    let through = |line: &mut dyn Line, sure: bool| match chip {
        Some((c, s)) if s == sure => nvme(line, c),
        _ => Err(Cause::Silent),
    };
    // Some of these chips make up answers of a SATA disk, so NVMe comes first
    // where it is likely.
    let mut answer = through(line, true);
    if answer == Err(Cause::Silent) {
        answer = ata(line)
    }
    if answer == Err(Cause::Silent) {
        answer = through(line, false)
    }
    answer
}

/// Readable part of a fixed text field.
fn field(b: &[u8]) -> String {
    let s: String = b
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| {
            if c.is_ascii_graphic() {
                *c as char
            } else {
                ' '
            }
        })
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn small(v: u64) -> Option<i16> {
    i16::try_from(v).ok().filter(|t| (1..=125).contains(t))
}

const IDENTIFY: u8 = 0xec;
const SMART: u8 = 0xb0;
/// An ATA command inside a SCSI one, in its short or long form.
fn wrap(long: bool, features: u8, low: u8, command: u8, reads: bool) -> Vec<u8> {
    // Reading takes one block by PIO. Without data the registers come back.
    let (protocol, flags, count) = if reads {
        (4 << 1, 0x0e, 1)
    } else {
        (3 << 1, 0x2c, 0)
    };
    let [mid, high] = if command == SMART {
        [0x4f, 0xc2]
    } else {
        [0, 0]
    };
    let device = 0xa0;
    if long {
        vec![
            0x85, protocol, flags, 0, features, 0, count, 0, low, 0, mid, 0, high, device, command,
            0,
        ]
    } else {
        vec![
            0xa1, protocol, flags, features, count, low, mid, high, device, command, 0, 0,
        ]
    }
}
fn block(line: &mut dyn Line, long: bool, features: u8, command: u8) -> Result<Vec<u8>, Cause> {
    let mut b = vec![0; 512];
    let low = u8::from(features == 0xd1);
    let r = line.send(&wrap(long, features, low, command, true), Data::In(&mut b))?;
    if r.good { Ok(b) } else { Err(Cause::Silent) }
}
/// Whether the disk predicts its own failure, from the registers it returns.
fn failing(sense: &[u8]) -> Option<bool> {
    let kind = sense.first()? & 0x7f;
    let (mid, high) = match kind {
        0x72 | 0x73 => {
            let mut at = 8;
            loop {
                let (code, len) = (*sense.get(at)?, *sense.get(at + 1)?);
                if code == 9 {
                    break (*sense.get(at + 9)?, *sense.get(at + 11)?);
                }
                at += 2 + usize::from(len);
            }
        }
        0x70 | 0x71 => (*sense.get(10)?, *sense.get(11)?),
        _ => return None,
    };
    match (mid, high) {
        (0x4f, 0xc2) => Some(false),
        (0xf4, 0x2c) => Some(true),
        _ => None,
    }
}
fn ata(line: &mut dyn Line) -> Result<Health, Cause> {
    for long in [false, true] {
        let id = match block(line, long, 0, IDENTIFY) {
            Ok(b) => b,
            Err(Cause::Silent) => continue,
            Err(e) => return Err(e),
        };
        let at = |n: usize| word(&id, n * 2).unwrap_or(0);
        // Letters lie in swapped pairs.
        let text = |from: usize, to: usize| {
            let pairs = (from..to).flat_map(|n| at(n).to_be_bytes());
            field(&pairs.collect::<Vec<_>>())
        };
        let model = text(27, 47);
        if at(0) & 0x8000 != 0 || model.is_empty() {
            continue;
        }
        if at(83) & 0xc000 == 0x4000 && at(82) & 1 == 0 {
            return Err(Cause::Silent);
        }
        if at(87) & 0xc000 == 0x4000 && at(85) & 1 == 0 {
            return Err(Cause::Off);
        }
        let sound = |b: &Vec<u8>| b.iter().fold(0_u8, |a, v| a.wrapping_add(*v)) == 0;
        let Some(data) = block(line, long, 0xd0, SMART).ok().filter(sound) else {
            continue;
        };
        let limits = block(line, long, 0xd1, SMART).ok().filter(sound);
        let asked = line.send(&wrap(long, 0xda, 0, SMART, false), Data::None);
        let mut h = Health {
            model,
            serial: text(10, 20),
            firmware: text(23, 27),
            turns: Some(at(217)).filter(|n| *n == 1 || (0x401..0xffff).contains(n)),
            failing: asked.ok().and_then(|r| failing(&r.sense)),
            attributes: attributes(&data, limits.as_deref()),
            ..Default::default()
        };
        if h.attributes.is_empty() {
            continue;
        }
        interpret(&mut h);
        return Ok(h);
    }
    Err(Cause::Silent)
}
fn attributes(data: &[u8], limits: Option<&[u8]>) -> Vec<Attribute> {
    let rows = |b: &[u8]| -> Vec<[u8; 12]> {
        let table = b.get(2..362).unwrap_or_default();
        table.as_chunks::<12>().0.to_vec()
    };
    let limits = rows(limits.unwrap_or_default());
    rows(data)
        .into_iter()
        .filter(|r| r[0] != 0)
        .map(|r| Attribute {
            id: r[0],
            flags: u16::from_le_bytes([r[1], r[2]]),
            now: r[3],
            worst: r[4],
            limit: limits.iter().find(|l| l[0] == r[0]).map_or(0, |l| l[1]),
            raw: u64::from_le_bytes([r[5], r[6], r[7], r[8], r[9], r[10], 0, 0]),
        })
        .collect()
}
/// Makers agree on few attributes, so only what is certain gets a meaning.
fn interpret(h: &mut Health) {
    let name = h.model.to_ascii_uppercase();
    let from = |all: &[&str]| all.iter().any(|m| name.starts_with(m));
    let raw = |id| h.attribute(id).map(|a| a.raw);
    // The upper bytes hold the lowest and highest one ever.
    let temperature = |id| small(raw(id)? & 0xff);
    let hours = raw(0x09).map(|v| v & 0xffff_ffff);
    let points = |id| {
        let left = h.attribute(id)?.now;
        (left <= 100).then_some(left)
    };
    let micron = from(&["CT", "MICRON", "CRUCIAL"]);
    let samsung = from(&["SAMSUNG"]);
    let intel = from(&["INTEL", "SSDSC"]);
    let kingston = from(&["KINGSTON", "PNY", "PATRIOT", "GOODRAM", "CORSAIR", "SPCC"]);
    let wd = from(&["WDC WDS", "WD BLUE", "WD GREEN", "SANDISK"]);
    let solid = h.turns == Some(1);
    let unit = if intel {
        Some(32 << 20)
    } else if solid && (kingston || wd) {
        Some(1 << 30)
    } else if samsung || !solid && h.turns.is_some() {
        Some(512)
    } else {
        None
    };
    let total = |id| {
        let count = raw(id).filter(|n| *n > 0)?;
        count.checked_mul(unit?).filter(|n| *n < 1 << 58)
    };
    let written = if micron {
        raw(0xf6).map(|v| v * 512)
    } else {
        total(0xf1)
    };
    let life = if !solid {
        None
    } else if samsung {
        points(0xb1)
    } else if micron {
        points(0xca)
    } else if intel {
        points(0xe9)
    } else {
        points(0xe7)
    };
    let (starts, read) = (raw(0x0c).map(|v| v & 0xffff_ffff), total(0xf2));
    h.temperature = temperature(0xc2).or(temperature(0xbe));
    // Some makers count minutes or put something else there.
    h.hours = hours.filter(|n| *n < 300_000);
    h.starts = starts;
    h.written = written;
    h.read = read;
    h.life = life;
}

/// One administration command of NVMe that reads `into`.
fn admin(
    line: &mut dyn Line,
    chip: Chip,
    opcode: u8,
    argument: u32,
    into: &mut [u8],
) -> Result<(), Cause> {
    let good = |r: Reply| {
        if r.good { Ok(()) } else { Err(Cause::Silent) }
    };
    let size = into.len() as u32;
    let [a0, _, a2, a3] = argument.to_le_bytes();
    match chip {
        Chip::Asmedia => {
            let mut c = [0; 16];
            (c[0], c[1], c[3], c[6], c[7]) = (0xe6, opcode, a0, a3, a2);
            good(line.send(&c, Data::In(into))?)
        }
        Chip::Realtek => {
            let mut c = [0; 16];
            c[0] = 0xe4;
            c[1..3].copy_from_slice(&(size as u16).to_le_bytes());
            (c[3], c[4]) = (opcode, a0);
            good(line.send(&c, Data::In(into))?)
        }
        Chip::Jmicron => {
            const MARK: u32 = u32::from_le_bytes(*b"NVME");
            // Three steps: hand the command over, take the data, ask how it went.
            let step = |kind: u8, n: u32| {
                let [_, x, y, z] = n.to_be_bytes();
                [0xa1, 0x80 | kind, 0, x, y, z, 0, 0, 0, 0, 0, 0]
            };
            let mut order = [0; 512];
            let mut put = |n: usize, v: u32| order[n * 4..][..4].copy_from_slice(&v.to_le_bytes());
            put(0, MARK);
            put(2, opcode.into());
            put(3, if opcode == 2 { u32::MAX } else { 0 });
            put(12, argument);
            good(line.send(&step(0, 512), Data::Out(&order))?)?;
            good(line.send(&step(2, size), Data::In(into))?)?;
            let mut end = [0; 512];
            good(line.send(&step(15, 512), Data::In(&mut end))?)?;
            let at = |n: usize| super::dword(&end, n * 4).unwrap_or(0);
            if at(0) == MARK && at(5) >> 17 == 0 {
                Ok(())
            } else {
                Err(Cause::Silent)
            }
        }
    }
}
fn nvme(line: &mut dyn Line, chip: Chip) -> Result<Health, Cause> {
    let mut id = vec![0; 4096];
    admin(line, chip, 6, 1, &mut id)?;
    let mut log = vec![0; 512];
    admin(line, chip, 2, 0x007f_0002, &mut log)?;
    let model = field(&id[24..64]);
    let number = |at: usize| u64::from_le_bytes(log[at..at + 8].try_into().unwrap_or_default());
    let kelvin = |v: u16| small(u64::from(v).checked_sub(273)?);
    // A chip without such a disk may well answer with rubbish.
    if model.is_empty() || log[3] > 100 || log[4] > 100 || log.iter().all(|b| *b == 0) {
        return Err(Cause::Silent);
    }
    let temperature = kelvin(u16::from_le_bytes([log[1], log[2]]));
    // Counted in thousands of blocks of 512 bytes.
    let bytes = |at| number(at).checked_mul(512_000);
    let values = [
        log[0].into(),
        temperature.unwrap_or(0) as u64,
        log[3].into(),
        log[4].into(),
        log[5].into(),
        number(32),
        number(48),
        number(64),
        number(80),
        number(96),
        number(112),
        number(128),
        number(144),
        number(160),
        number(176),
    ];
    let row = |(id, raw)| Attribute {
        id,
        raw,
        ..Default::default()
    };
    Ok(Health {
        serial: field(&id[4..24]),
        firmware: field(&id[64..72]),
        nvme: true,
        turns: Some(1),
        temperature,
        hot: word(&id, 266).and_then(kelvin),
        hours: Some(number(128)),
        starts: Some(number(112)),
        written: bytes(48),
        read: bytes(32),
        life: Some(100_u8.saturating_sub(log[5])),
        failing: None,
        warning: log[0],
        attributes: (1..).zip(values).map(row).collect(),
        model,
    })
}

/// What an attribute counts, in English and Polish.
pub fn attribute(id: u8, nvme: bool) -> [&'static str; 2] {
    if nvme {
        return match id {
            1 => ["Warnings", "Ostrzeżenia"],
            2 => ["Temperature", "Temperatura"],
            3 => ["Spare blocks left", "Wolne bloki zapasowe"],
            4 => ["Lowest safe spare", "Najmniejszy bezpieczny zapas"],
            5 => ["Life used", "Zużycie"],
            6 => ["Data read", "Odczytane dane"],
            7 => ["Data written", "Zapisane dane"],
            8 => ["Read commands", "Polecenia odczytu"],
            9 => ["Write commands", "Polecenia zapisu"],
            10 => ["Time under load", "Czas pod obciążeniem"],
            11 => ["Times switched on", "Liczba włączeń"],
            12 => ["Hours switched on", "Godziny pracy"],
            13 => ["Sudden losses of power", "Nagłe utraty zasilania"],
            14 => ["Data errors", "Błędy danych"],
            15 => ["Entries in the error log", "Wpisy w dzienniku błędów"],
            _ => ["Other", "Inne"],
        };
    }
    match id {
        1 => ["Read errors", "Błędy odczytu"],
        2 => ["Throughput", "Wydajność"],
        3 => ["Time to spin up", "Czas rozpędzania"],
        4 => ["Starts and stops", "Uruchomienia i zatrzymania"],
        5 => ["Replaced sectors", "Sektory zastąpione zapasowymi"],
        7 => ["Seek errors", "Błędy pozycjonowania głowicy"],
        8 => ["Seek speed", "Szybkość pozycjonowania głowicy"],
        9 => ["Hours switched on", "Godziny pracy"],
        10 => ["Retries to spin up", "Ponowne próby rozpędzenia"],
        11 => ["Calibration retries", "Ponowne kalibracje"],
        12 => ["Times switched on", "Liczba włączeń"],
        170 => ["Spare blocks", "Bloki zapasowe"],
        171 | 181 => ["Failed writes to cells", "Nieudane zapisy komórek"],
        172 | 182 => ["Failed erases of cells", "Nieudane kasowania komórek"],
        173 | 177 => ["Wear of cells", "Zużycie komórek"],
        174 => ["Sudden losses of power", "Nagłe utraty zasilania"],
        179 => ["Spare blocks in use", "Użyte bloki zapasowe"],
        180 => ["Spare blocks left", "Wolne bloki zapasowe"],
        183 => ["Drops to a slower link", "Spadki prędkości łącza"],
        184 => ["Errors inside the disk", "Błędy przesyłania w dysku"],
        187 => [
            "Errors that could not be corrected",
            "Błędy nie do naprawienia",
        ],
        188 => [
            "Commands that took too long",
            "Polecenia bez odpowiedzi na czas",
        ],
        189 => [
            "Writes with the head too high",
            "Zapisy przy zbyt wysokiej głowicy",
        ],
        190 => ["Temperature of the case", "Temperatura obudowy"],
        191 => ["Shocks", "Wstrząsy"],
        192 => [
            "Emergency parkings of the head",
            "Awaryjne parkowania głowicy",
        ],
        193 | 225 => ["Parkings of the head", "Parkowania głowicy"],
        194 => ["Temperature", "Temperatura"],
        195 => ["Corrected errors", "Błędy naprawione"],
        196 => ["Attempts to replace sectors", "Próby zastąpienia sektorów"],
        197 => ["Unstable sectors", "Niepewne sektory"],
        198 => ["Unreadable sectors", "Sektory nie do odczytania"],
        199 => ["Errors on the way to the disk", "Błędy transmisji do dysku"],
        200 => ["Write errors", "Błędy zapisu"],
        202 | 231 => ["Life left", "Pozostała żywotność"],
        206 => ["Failed writes", "Nieudane zapisy"],
        222 => ["Hours with the head out", "Godziny z wysuniętą głowicą"],
        223 => [
            "Retries to move the head out",
            "Ponowne próby wysunięcia głowicy",
        ],
        232 => ["Spare left", "Pozostały zapas"],
        233 => ["Wear of the medium", "Zużycie nośnika"],
        240 => ["Hours of the head in the air", "Godziny lotu głowicy"],
        241 | 246 => ["Data written", "Zapisane dane"],
        242 => ["Data read", "Odczytane dane"],
        254 => ["Falls", "Upadki"],
        _ => ["Known only to the maker", "Znane tylko producentowi"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A disk behind a chip that understands only some commands.
    #[derive(Default)]
    struct Fake {
        /// By the command inside, for the short and long ATA form.
        ata: HashMap<(u8, u8), Vec<u8>>,
        long_only: bool,
        status: Option<[u8; 2]>,
        nvme: Option<(Chip, Vec<u8>, Vec<u8>)>,
        order: Vec<u8>,
        sent: Vec<u8>,
    }
    impl Line for Fake {
        fn send(&mut self, c: &[u8], data: Data) -> Result<Reply, Cause> {
            self.sent.push(c[0]);
            let good = || {
                Ok(Reply {
                    good: true,
                    ..Default::default()
                })
            };
            let page = |op: u8, id: &[u8], log: &[u8], into: &mut [u8]| {
                let from = if op == 6 { id } else { log };
                into.copy_from_slice(&from[..into.len()])
            };
            match (&self.nvme, c[0], data) {
                (Some((Chip::Asmedia, id, log)), 0xe6, Data::In(b)) => {
                    assert_eq!(c.len(), 16);
                    assert!(c[1] == 6 && c[3] == 1 || c[1] == 2 && c[3] == 2 && c[7] == 0x7f);
                    page(c[1], id, log, b);
                    good()
                }
                (Some((Chip::Realtek, id, log)), 0xe4, Data::In(b)) => {
                    assert_eq!(usize::from(c[1]) | usize::from(c[2]) << 8, b.len());
                    page(c[3], id, log, b);
                    good()
                }
                (Some((Chip::Jmicron, id, log)), 0xa1, data) if c[1] & 0x80 != 0 => {
                    match (c[1] & 0x7f, data) {
                        (0, Data::Out(b)) => self.order = b.to_vec(),
                        (2, Data::In(b)) => {
                            let n = u32::from_be_bytes([0, c[3], c[4], c[5]]);
                            assert_eq!(n as usize, b.len());
                            assert_eq!(&self.order[..4], b"NVME");
                            page(self.order[8], id, log, b)
                        }
                        (15, Data::In(b)) => b[..4].copy_from_slice(b"NVME"),
                        _ => panic!("step"),
                    }
                    good()
                }
                (_, 0xa1 | 0x85, data) if (c[0] == 0x85) == self.long_only => {
                    let long = c[0] == 0x85;
                    let (feature, command) = if long { (c[4], c[14]) } else { (c[3], c[9]) };
                    match (data, self.ata.get(&(command, feature)), self.status) {
                        (Data::In(b), Some(v), _) => {
                            b.copy_from_slice(v);
                            good()
                        }
                        (Data::None, _, Some([mid, high])) => {
                            let mut sense = vec![0; 22];
                            (sense[0], sense[8], sense[9]) = (0x72, 9, 12);
                            (sense[17], sense[19]) = (mid, high);
                            Ok(Reply { good: false, sense })
                        }
                        _ => Ok(Reply::default()),
                    }
                }
                _ => Ok(Reply::default()),
            }
        }
    }
    fn identify(model: &str, turns: u16) -> Vec<u8> {
        let mut b = vec![0; 512];
        let mut text = |word: usize, len: usize, s: &str| {
            let s = format!("{s:<len$}");
            for (i, pair) in s.as_bytes().chunks(2).enumerate() {
                b[(word + i) * 2..][..2].copy_from_slice(&[pair[1], pair[0]]);
            }
        };
        text(10, 20, "S1234567");
        text(23, 8, "FW10");
        text(27, 40, model);
        let mut put = |word: usize, v: u16| b[word * 2..][..2].copy_from_slice(&v.to_le_bytes());
        for (n, v) in [(82, 1), (83, 0x4000), (85, 1), (87, 0x4000), (217, turns)] {
            put(n, v)
        }
        b
    }
    fn table(rows: &[(u8, u8, u8, u64)], limits: bool) -> Vec<u8> {
        let mut b = vec![0; 512];
        for (i, (id, flags, now, raw)) in rows.iter().enumerate() {
            let r = &mut b[2 + i * 12..][..12];
            if limits {
                (r[0], r[1]) = (*id, *now)
            } else {
                (r[0], r[1], r[3], r[4]) = (*id, *flags, *now, *now);
                r[5..11].copy_from_slice(&raw.to_le_bytes()[..6]);
            }
        }
        b[511] = 0_u8.wrapping_sub(b.iter().fold(0, |a: u8, v| a.wrapping_add(*v)));
        b
    }
    fn disk(model: &str, turns: u16, rows: &[(u8, u8, u8, u64)]) -> Fake {
        let limits = table(&[(5, 0, 36, 0), (9, 0, 0, 0)], true);
        Fake {
            ata: [
                ((IDENTIFY, 0), identify(model, turns)),
                ((SMART, 0xd0), table(rows, false)),
                ((SMART, 0xd1), limits),
            ]
            .into(),
            status: Some([0x4f, 0xc2]),
            ..Default::default()
        }
    }
    #[test]
    fn a_hard_disk_in_a_case() {
        let rows = [
            (5, 3, 100, 0),
            (9, 2, 95, 4321),
            (12, 2, 100, 210),
            (194, 2, 60, 0x0028_0014_0022),
            (197, 2, 100, 0),
            (241, 2, 100, 2_000_000_000),
        ];
        for long_only in [false, true] {
            let mut d = disk("WDC WD10JPVX-22JC3T0", 5400, &rows);
            d.long_only = long_only;
            let h = read(&mut d, 0x1234, 1).unwrap();
            assert_eq!(h.model, "WDC WD10JPVX-22JC3T0");
            assert_eq!(
                (h.serial.as_str(), h.firmware.as_str()),
                ("S1234567", "FW10")
            );
            assert_eq!((h.hours, h.starts), (Some(4321), Some(210)));
            assert_eq!((h.temperature, h.turns), (Some(34), Some(5400)));
            assert_eq!(h.written, Some(1_024_000_000_000));
            assert_eq!((h.life, h.failing), (None, Some(false)));
            assert_eq!(h.attribute(5).unwrap().limit, 36);
            assert_eq!(h.grade(), Grade::Good);
        }
    }
    #[test]
    fn worn_and_dying_disks() {
        let read = |mut d: Fake| read(&mut d, 0, 0).unwrap();
        let h = read(disk(
            "ST1000LM024",
            5400,
            &[(5, 3, 90, 8), (197, 2, 100, 2)],
        ));
        assert_eq!(h.reasons(), [Reason::Pending(2), Reason::Moved(8)]);
        assert_eq!(h.grade(), Grade::Caution);
        // Fewer points than the maker allows.
        let h = read(disk("ST1000LM024", 5400, &[(5, 3, 20, 900)]));
        assert_eq!(h.reasons()[0], Reason::Failing);
        assert_eq!(h.grade(), Grade::Bad);
        // Flash replaces blocks all its life, only its wear counts.
        let mut d = disk(
            "Samsung SSD 870 EVO 1TB",
            1,
            &[(5, 3, 100, 8), (177, 3, 7, 1500)],
        );
        d.status = Some([0xf4, 0x2c]);
        let h = read(d);
        assert_eq!(h.life, Some(7));
        assert_eq!(h.reasons(), [Reason::Failing, Reason::Worn(7)]);
    }
    #[test]
    fn disks_behind_nvme_chips() {
        let mut id = vec![0; 4096];
        id[4..12].copy_from_slice(b"SN 42   ");
        id[24..36].copy_from_slice(b"Fast Disk 2 ");
        id[266..268].copy_from_slice(&(273 + 80_u16).to_le_bytes());
        let mut log = vec![0; 512];
        log[1..3].copy_from_slice(&(273 + 41_u16).to_le_bytes());
        (log[3], log[4], log[5]) = (100, 10, 3);
        log[48..56].copy_from_slice(&2_000_000_u64.to_le_bytes());
        log[112] = 77;
        log[128] = 200;
        for (chip, vid, pid) in [
            (Chip::Asmedia, 0x174c, 0x2362),
            (Chip::Realtek, 0x0bda, 0x9210),
            (Chip::Jmicron, 0x152d, 0x0583),
            // Not in the list, so the way of SATA disks is tried first.
            (Chip::Asmedia, 0x04e8, 0x1111),
        ] {
            let mut d = Fake {
                nvme: Some((chip, id.clone(), log.clone())),
                ..Default::default()
            };
            let h = read(&mut d, vid, pid).unwrap();
            assert_eq!(
                (h.model.as_str(), h.serial.as_str()),
                ("Fast Disk 2", "SN 42")
            );
            assert_eq!((h.temperature, h.hot), (Some(41), Some(80)));
            assert_eq!((h.life, h.hours, h.starts), (Some(97), Some(200), Some(77)));
            assert_eq!(h.written, Some(1_024_000_000_000));
            assert_eq!(h.attributes.len(), 15);
            assert_eq!(h.grade(), Grade::Good);
            let bad = Health { warning: 1, ..h };
            assert_eq!(bad.reasons(), [Reason::Spare]);
        }
    }
    #[test]
    fn chips_that_do_not_answer() {
        let mut none = Fake::default();
        assert_eq!(read(&mut none, 0x174c, 0x55aa), Err(Cause::Silent));
        // Commands of one maker never reach an unknown chip.
        let mut other = Fake::default();
        assert_eq!(read(&mut other, 0x1234, 1), Err(Cause::Silent));
        assert_eq!(other.sent, [0xa1, 0x85]);
        let mut off = disk("ST1000LM024", 5400, &[(5, 3, 90, 8)]);
        off.ata.get_mut(&(IDENTIFY, 0)).unwrap()[170] = 0;
        assert_eq!(read(&mut off, 1, 1), Err(Cause::Off));
        // The result travels between two processes.
        let h = read(&mut disk("X", 1, &[(9, 0, 1, 5)]), 0, 0);
        let s = serde_json::to_string(&h).unwrap();
        let back: Result<Health, Cause> = serde_json::from_str(&s).unwrap();
        assert_eq!(back, h);
    }
}
