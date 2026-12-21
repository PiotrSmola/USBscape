//! File benchmark policy and measurements. Only a confirmed request may enter run().
use rand_core::{RngCore, SeedableRng};
use rand_xoshiro::Xoshiro256PlusPlus;
use serde::{Deserialize, Serialize};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use usb_core::{Speed, Volume};
#[cfg(windows)]
mod ffi;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as ffi;

pub const MIB: u64 = 1024 * 1024;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    #[default]
    Quick,
    Standard,
    Endurance,
    Capacity,
    #[cfg(windows)]
    RawRead,
}
impl Profile {
    pub fn raw(self) -> bool {
        #[cfg(windows)]
        {
            self == Self::RawRead
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    pub fn bytes(self, free: u64) -> Result<u64, Failure> {
        let available = free.saturating_sub((free / 100).clamp(64 * MIB, 1024 * MIB)) / MIB * MIB;
        let size = match self {
            Self::Quick => 256 * MIB,
            Self::Standard => 1024 * MIB,
            Self::Endurance => (free / 2 / MIB * MIB).min(available),
            Self::Capacity => available,
            #[cfg(windows)]
            Self::RawRead => return Ok(256 * MIB),
        };
        if size < MIB || size > available {
            Err(Failure::Space)
        } else {
            Ok(size)
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub second: f32,
    pub mbs: f32,
    pub write: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metric {
    pub write: bool,
    pub block: u32,
    pub queue: u32,
    pub mbs: f64,
    pub iops: f64,
    pub min: f64,
    pub max: f64,
}
impl Metric {
    fn new(job: Job, mut rates: Vec<f64>) -> Self {
        rates.sort_by(f64::total_cmp);
        let mbs = rates[rates.len() / 2];
        Self {
            write: job.write,
            block: job.block,
            queue: job.queue,
            mbs,
            iops: mbs * 1e6 / f64::from(job.block),
            min: rates[0],
            max: rates[rates.len() - 1],
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub profile: Profile,
    pub bytes: u64,
    pub metrics: Vec<Metric>,
    pub samples: Vec<Sample>,
}
/// A lasting fall in write speed, usually the end of the drive's fast cache.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slowdown {
    pub second: f32,
    pub before: f32,
    pub after: f32,
    /// Bytes written before the speed fell.
    pub bytes: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Slow,
    Average,
    Fast,
    Unknown,
}
impl Report {
    /// Median rate for one kind of access.
    pub fn metric(&self, write: bool, block: u32, queue: u32) -> Option<&Metric> {
        self.metrics
            .iter()
            .find(|m| (m.write, m.block, m.queue) == (write, block, queue))
    }
    /// Passes that disagree this much point at interference, e.g. an antivirus.
    pub fn unsteady(&self) -> bool {
        self.metrics
            .iter()
            .any(|m| m.block as u64 == MIB && m.mbs > 0. && (m.max - m.min) / m.mbs > 0.5)
    }
    /// Only continuous writes can show a cache running out.
    pub fn slowdown(&self) -> Option<Slowdown> {
        if !matches!(self.profile, Profile::Endurance | Profile::Capacity) {
            return None;
        }
        let s: Vec<_> = self.samples.iter().filter(|s| s.write).collect();
        const WINDOW: usize = 8;
        if s.len() < 2 * WINDOW {
            return None;
        }
        let mut sums = vec![0f64];
        for x in &s {
            sums.push(sums[sums.len() - 1] + f64::from(x.mbs));
        }
        let mean = |a: usize, b: usize| (sums[b] - sums[a]) / (b - a) as f64;
        // The split where the sides differ most, given each side is long enough.
        let at = (WINDOW..=s.len() - WINDOW).max_by(|&a, &b| {
            let gap = |i| mean(0, i) - mean(i, s.len());
            gap(a).total_cmp(&gap(b))
        })?;
        let (before, after) = (mean(0, at), mean(at, s.len()));
        if after > before * 0.7 {
            return None;
        }
        let bytes = (0..at)
            .map(|i| {
                let from = if i == 0 { 0. } else { s[i - 1].second };
                f64::from(s[i].mbs) * f64::from(s[i].second - from) * 1e6
            })
            .sum::<f64>();
        Some(Slowdown {
            second: s[at].second,
            before: before as f32,
            after: after as f32,
            bytes: bytes as u64,
        })
    }
    pub fn grade(&self, speed: Speed) -> Grade {
        let best = self
            .metrics
            .iter()
            .filter(|m| u64::from(m.block) == MIB)
            .map(|m| m.mbs)
            .fold(0., f64::max);
        if speed == Speed::Unknown || best == 0. {
            return Grade::Unknown;
        }
        match best / speed.reference_mbs() {
            r if r >= 0.7 => Grade::Fast,
            r if r >= 0.25 => Grade::Average,
            _ => Grade::Slow,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Cancelled,
    Space,
    Changed,
    System,
    Unsupported,
    Corrupt(u64),
    Io(String),
}
impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Prepare,
    Warmup,
    Read,
    Write,
    Verify,
}
#[derive(Clone, Debug)]
pub struct Progress {
    pub phase: Phase,
    pub fraction: f32,
    pub sample: Option<Sample>,
    pub block: u32,
    pub queue: u32,
}
#[derive(Clone, Copy)]
struct Job {
    write: bool,
    block: u32,
    queue: u32,
}
impl Job {
    fn seq(write: bool) -> Self {
        Self {
            write,
            block: MIB as u32,
            queue: 8,
        }
    }
}
struct Meter<'a> {
    stop: &'a AtomicBool,
    send: &'a mut dyn FnMut(Progress),
    start: Instant,
    last: Instant,
    last_bytes: u64,
    phase: Phase,
    job: Job,
    base: f32,
    weight: f32,
    samples: Vec<Sample>,
}
impl Meter<'_> {
    fn begin(&mut self, phase: Phase, job: Job, base: f32, weight: f32) {
        self.phase = phase;
        self.job = job;
        self.base = base;
        self.weight = weight;
        self.last_bytes = 0;
        self.last = Instant::now();
        (self.send)(Progress {
            phase,
            block: job.block,
            queue: job.queue,
            fraction: base,
            sample: None,
        });
    }
    fn check(&self) -> Result<(), Failure> {
        if self.stop.load(Ordering::Relaxed) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }
    fn progress(&mut self, n: u64, total: u64, pass_bytes: u64) -> Result<(), Failure> {
        self.check()?;
        let elapsed = self.last.elapsed().as_secs_f64();
        self.last_bytes += n;
        // A fast drive can finish an entire pass before the first 250 ms tick.
        // Use the whole pass as a single point without sampling a tiny tail
        // after a longer pass (which would distort the chart).
        let short_pass = self.last_bytes == total
            && total == pass_bytes
            && !matches!(self.phase, Phase::Prepare | Phase::Warmup);
        if elapsed >= 0.25 || (short_pass && elapsed > 0.) {
            let sample = if matches!(self.phase, Phase::Prepare | Phase::Warmup) {
                None
            } else {
                let s = Sample {
                    second: self.start.elapsed().as_secs_f32(),
                    mbs: (self.last_bytes as f64 / elapsed / 1e6) as _,
                    write: self.job.write,
                };
                self.samples.push(s.clone());
                Some(s)
            };
            (self.send)(Progress {
                phase: self.phase,
                fraction: (self.base + self.weight * total as f32).min(1.0),
                sample,
                block: self.job.block,
                queue: self.job.queue,
            });
            self.last_bytes = 0;
            self.last = Instant::now();
        }
        Ok(())
    }
}
fn pattern(buf: &mut [u8], session: u64, index: u64) {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(session ^ index);
    rng.fill_bytes(&mut buf[20..]);
    buf[..8].copy_from_slice(&session.to_le_bytes());
    buf[8..16].copy_from_slice(&index.to_le_bytes());
    let crc = crc32fast::hash(&buf[20..]);
    buf[16..20].copy_from_slice(&crc.to_le_bytes());
}
fn verify(buf: &[u8], session: u64, index: u64) -> Result<(), Failure> {
    if buf.len() < 20
        || buf[..8] != session.to_le_bytes()
        || buf[8..16] != index.to_le_bytes()
        || buf[16..20] != crc32fast::hash(&buf[20..]).to_le_bytes()
    {
        Err(Failure::Corrupt(index))
    } else {
        Ok(())
    }
}
#[derive(Clone, Copy)]
struct Pass {
    job: Job,
    bytes: u64,
    verify: Option<(u64, u64)>,
    deadline: Option<Instant>,
}
impl Pass {
    fn offset(&self, i: u64, rng: &mut Xoshiro256PlusPlus) -> u64 {
        let b = u64::from(self.job.block);
        if b == 4096 {
            rng.next_u64() % (self.bytes / b) * b
        } else {
            i * b
        }
    }
}
/// Validate the mounted volume again, then create exclusively owned temporary
/// files. The size is fixed to the amount approved in the confirmation dialog.
pub fn run(
    volume: &Volume,
    profile: Profile,
    approved: u64,
    stop: &AtomicBool,
    mut send: impl FnMut(Progress),
) -> Result<Report, Failure> {
    if volume.system {
        return Err(Failure::System);
    }
    if approved != profile.bytes(volume.free)? {
        return Err(Failure::Changed);
    }
    let start = Instant::now();
    let mut m = Meter {
        stop,
        send: &mut send,
        start,
        last: start,
        last_bytes: 0,
        phase: Phase::Prepare,
        job: Job::seq(true),
        base: 0.,
        weight: 0.,
        samples: Vec::new(),
    };
    m.check()?;
    let actual = usb_core::volume_info(&volume.drive).map_err(|_| Failure::Changed)?;
    if !actual.same_medium(volume) || actual.system {
        return Err(Failure::Changed);
    }
    if profile.bytes(actual.free)? < approved {
        return Err(Failure::Space);
    }
    if !actual.sector.is_power_of_two() || actual.sector > 4096 {
        return Err(Failure::Unsupported);
    }
    let dir = ffi::WorkDir::new(&actual, profile.raw())?;
    let mut out = Report {
        profile,
        bytes: approved,
        ..Default::default()
    };
    if matches!(profile, Profile::Capacity | Profile::Endurance) {
        // Keep every segment open until verification finishes. This catches
        // wraparound across files on FAT32 as well as within a segment.
        let session = rand_core::OsRng.next_u64();
        let limit = (profile == Profile::Endurance).then(|| start + Duration::from_secs(1200));
        let mut files = Vec::new();
        let mut done = 0;
        while done < approved && limit.is_none_or(|d| Instant::now() < d) {
            m.check()?;
            let n = (approved - done).min(if actual.fs.eq_ignore_ascii_case("FAT32") {
                2048 * MIB
            } else {
                32768 * MIB
            });
            let mut file = dir.open(files.len(), n)?;
            let verify = (profile == Profile::Capacity).then_some((session, done / MIB));
            let job = Job::seq(true);
            let weight = if verify.is_some() { 0.5 } else { 1. } / approved as f32;
            m.begin(Phase::Write, job, done as f32 * weight, weight);
            let wrote = file.transfer(
                Pass {
                    job,
                    bytes: n,
                    verify,
                    deadline: limit,
                },
                &mut m,
            )?;
            files.push((file, done, n));
            done += wrote;
            if wrote < n {
                break;
            }
        }
        out.bytes = done;
        out.metrics.push(Metric::new(
            Job::seq(true),
            vec![done as f64 / start.elapsed().as_secs_f64() / 1e6],
        ));
        if profile == Profile::Capacity {
            let read = Instant::now();
            for (mut file, at, n) in files {
                let job = Job::seq(false);
                let w = 0.5 / approved as f32;
                m.begin(Phase::Verify, job, 0.5 + at as f32 * w, w);
                file.transfer(
                    Pass {
                        job,
                        bytes: n,
                        verify: Some((session, at / MIB)),
                        deadline: None,
                    },
                    &mut m,
                )?;
            }
            out.metrics.push(Metric::new(
                Job::seq(false),
                vec![done as f64 / read.elapsed().as_secs_f64() / 1e6],
            ));
        }
    } else {
        let mut file = dir.open(0, approved)?;
        let pass = |job, bytes| Pass {
            job,
            bytes,
            deadline: None,
            verify: None,
        };
        if !profile.raw() {
            m.begin(Phase::Prepare, Job::seq(true), 0., 0.1 / approved as f32);
            file.transfer(pass(Job::seq(true), approved), &mut m)?;
        }
        m.begin(Phase::Warmup, Job::seq(false), 0.1, 0.);
        let warm = Instant::now();
        while warm.elapsed() < Duration::from_secs(2) {
            file.transfer(pass(Job::seq(false), 8 * MIB), &mut m)?;
        }
        let mut jobs = vec![Job::seq(false)];
        if !profile.raw() {
            jobs.push(Job::seq(true))
        }
        if profile == Profile::Standard {
            for (block, queue) in [(MIB as u32, 1), (4096, 32), (4096, 1)] {
                for write in [false, true] {
                    jobs.push(Job {
                        write,
                        block,
                        queue,
                    });
                }
            }
        }
        let step = 0.9 / (jobs.len() * 3) as f32;
        for (i, job) in jobs.into_iter().enumerate() {
            let mut rates = Vec::new();
            for round in 0..3 {
                m.begin(
                    if job.write { Phase::Write } else { Phase::Read },
                    job,
                    0.1 + step * (3 * i + round) as f32,
                    step / approved as f32,
                );
                let mut p = pass(job, approved);
                if job.block == 4096 {
                    p.deadline = Some(Instant::now() + Duration::from_secs(5));
                }
                let now = Instant::now();
                let bytes = file.transfer(p, &mut m)?;
                rates.push(bytes as f64 / now.elapsed().as_secs_f64() / 1e6);
            }
            out.metrics.push(Metric::new(job, rates));
        }
    }
    m.check()?;
    out.samples = m.samples;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn charts_include_passes_shorter_than_one_sample_period() {
        let stop = AtomicBool::new(false);
        let start = Instant::now() - Duration::from_millis(10);
        let mut m = Meter {
            stop: &stop,
            send: &mut |_| {},
            start,
            last: start,
            last_bytes: 0,
            phase: Phase::Read,
            job: Job::seq(false),
            base: 0.,
            weight: 1. / MIB as f32,
            samples: vec![],
        };
        m.progress(MIB, MIB, MIB).unwrap();
        assert_eq!(m.samples.len(), 1);
        assert!(m.samples[0].mbs.is_finite() && m.samples[0].mbs > 0.);
        m.begin(Phase::Warmup, Job::seq(false), 0., 0.);
        m.progress(MIB, MIB, MIB).unwrap();
        assert_eq!(m.samples.len(), 1);
    }

    #[test]
    fn reserve_and_size() {
        assert_eq!(Profile::Quick.bytes(256 * MIB), Err(Failure::Space));
        assert_eq!(Profile::Standard.bytes(2048 * MIB), Ok(1024 * MIB));
        assert_eq!(Profile::Capacity.bytes(100 * MIB), Ok(36 * MIB));
        assert_eq!(Profile::Endurance.bytes(1024 * MIB), Ok(512 * MIB));
    }
    #[test]
    fn detect_corruption_and_wraparound() {
        let mut b = [0; 4096];
        pattern(&mut b, 11, 1);
        assert!(verify(&b, 11, 1).is_ok());
        assert_eq!(verify(&b, 11, 2), Err(Failure::Corrupt(2)));
        assert!(verify(&b, 12, 1).is_err());
        b[4010] ^= 1;
        assert!(verify(&b, 11, 1).is_err());
    }
    #[test]
    fn medians_and_grades() {
        let metric = Metric::new(Job::seq(false), vec![449., 15., 420.]);
        assert_eq!(metric.mbs, 420.);
        assert_eq!(metric.min, 15.);
        let r = Report {
            metrics: vec![metric],
            ..Default::default()
        };
        assert_eq!(r.grade(Speed::Super), Grade::Fast);
        assert_eq!(r.grade(Speed::Plus), Grade::Average);
        assert_eq!(r.grade(Speed::Dual), Grade::Slow);
    }
    #[test]
    fn cache_exhaustion_is_found_once_it_lasts() {
        let report = |rates: &[(usize, f32)]| {
            let mut samples = Vec::new();
            for &(n, mbs) in rates {
                for _ in 0..n {
                    let second = 0.25 * (samples.len() + 1) as f32;
                    samples.push(Sample {
                        second,
                        mbs,
                        write: true,
                    });
                }
            }
            Report {
                profile: Profile::Endurance,
                samples,
                ..Default::default()
            }
        };
        let d = report(&[(160, 950.), (200, 420.)]).slowdown().unwrap();
        assert_eq!((d.before, d.after, d.second), (950., 420., 40.25));
        assert_eq!(d.bytes, 38_000_000_000);
        assert_eq!(
            report(&[(100, 950.), (2, 50.), (100, 940.)]).slowdown(),
            None
        );
        assert_eq!(report(&[(9, 950.)]).slowdown(), None);
        let mut quick = report(&[(160, 950.), (200, 420.)]);
        quick.profile = Profile::Quick;
        assert_eq!(quick.slowdown(), None);
    }
    #[test]
    fn guard_before_io() {
        let stop = AtomicBool::new(true);
        let mut v = Volume {
            free: 2048 * MIB,
            ..Default::default()
        };
        let test = |vol: &Volume, size| run(vol, Profile::Quick, size, &stop, |_| {}).unwrap_err();
        assert_eq!(test(&v, 1), Failure::Changed);
        assert_eq!(test(&v, 256 * MIB), Failure::Cancelled);
        v.system = true;
        assert_eq!(test(&v, 256 * MIB), Failure::System);
    }
}
