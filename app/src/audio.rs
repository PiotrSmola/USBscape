//! Sound for the tests of microphones and headphones. A thread owns the streams
//! and ends with the test. Recordings stay in memory and are never saved.
use crate::Mail;
use cpal::{
    FromSample, I24, Sample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    time::Duration,
};

/// The longest recording in seconds.
pub const LONGEST: usize = 8;
/// A sweep goes through everything a person can hear in this many seconds.
pub const SWEEP: f32 = 20.;
pub const LOW: f32 = 20.;
pub const HIGH: f32 = 20_000.;

/// A microphone or an output as the system lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub id: String,
    pub name: String,
    pub records: bool,
    /// What programs use when nobody chooses.
    pub first: bool,
    pub rate: u32,
    pub channels: u16,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    Denied,
    Gone,
    Busy,
    Other(String),
}
enum Order {
    Tone(String),
    Record(String),
    Play,
    Quiet,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Nothing,
    Tone,
    Recording,
    Playing,
}
#[derive(Default)]
pub struct Board {
    /// None until the system answered.
    pub ends: Option<Vec<End>>,
    pub doing: Doing,
    pub fault: Option<Fault>,
    /// The recording, one channel.
    pub take: Vec<f32>,
    pub rate: u32,
    /// How far playing got, in samples of the recording.
    pub at: usize,
}
/// What the tone sounds like. The sound card reads it while it plays.
pub struct Knobs {
    hertz: AtomicU32,
    gain: AtomicU32,
    pub left: AtomicBool,
    pub right: AtomicBool,
    pub sweep: AtomicBool,
    on: AtomicBool,
    now: AtomicU32,
}
impl Knobs {
    fn new() -> Self {
        Self {
            hertz: AtomicU32::new(1000_f32.to_bits()),
            gain: AtomicU32::new(0),
            left: AtomicBool::new(true),
            right: AtomicBool::new(true),
            sweep: AtomicBool::new(false),
            on: AtomicBool::new(false),
            now: AtomicU32::new(0),
        }
    }
    pub fn set(&self, hertz: f32, volume: u8) {
        self.hertz.store(hertz.to_bits(), Relaxed);
        self.gain.store(gain(volume).to_bits(), Relaxed);
    }
    /// The frequency that plays right now.
    pub fn now(&self) -> f32 {
        f32::from_bits(self.now.load(Relaxed))
    }
}
/// Volume in percent as a factor. Ears work in decibels, and even the loudest
/// step leaves some room, so that nobody gets hurt.
fn gain(volume: u8) -> f32 {
    match volume {
        0 => 0.,
        v => 0.5 * 10_f32.powf((f32::from(v.min(100)) - 100.) * 0.5 / 20.),
    }
}
/// A sine without clicks: loudness and pitch glide to where they should be.
struct Tone {
    phase: f32,
    hertz: f32,
    gains: [f32; 2],
    /// Seconds into the sweep.
    time: f32,
}
impl Tone {
    fn new() -> Self {
        Self {
            phase: 0.,
            hertz: 0.,
            gains: [0.; 2],
            time: 0.,
        }
    }
    fn next(&mut self, k: &Knobs, rate: f32) -> [f32; 2] {
        let sweep = k.sweep.load(Relaxed);
        let goal = if sweep {
            self.time += 1. / rate;
            pitch(self.time / SWEEP)
        } else {
            self.time = 0.;
            f32::from_bits(k.hertz.load(Relaxed))
        };
        // About a fiftieth of a second to get there.
        let soft = (50. / rate).min(1.);
        self.hertz = if sweep || self.hertz == 0. {
            goal
        } else {
            self.hertz + (goal - self.hertz) * soft
        };
        self.phase = (self.phase + self.hertz / rate).fract();
        let over = sweep && self.time >= SWEEP || self.hertz * 2. >= rate;
        let on = k.on.load(Relaxed) && !over;
        let gain = f32::from_bits(k.gain.load(Relaxed));
        let v = (self.phase * std::f32::consts::TAU).sin();
        let sides = [&k.left, &k.right];
        std::array::from_fn(|i| {
            let goal = if on && sides[i].load(Relaxed) {
                gain
            } else {
                0.
            };
            self.gains[i] += (goal - self.gains[i]) * soft;
            v * self.gains[i]
        })
    }
}
/// A place between the lowest and the highest tone, from 0 to 1, as a pitch.
pub fn pitch(part: f32) -> f32 {
    LOW * (HIGH / LOW).powf(part.clamp(0., 1.))
}
pub fn part(hertz: f32) -> f32 {
    ((hertz / LOW).ln() / (HIGH / LOW).ln()).clamp(0., 1.)
}

/// How a recording turned out. Decibels below the loudest possible sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub peak: f32,
    /// The quietest tenth of the recording: the room and the microphone itself.
    pub noise: f32,
    /// The loud parts: usually the voice.
    pub voice: f32,
    pub clipped: bool,
}
fn decibels(v: f32) -> f32 {
    20. * v.max(1e-5).log10()
}
/// Mean strength of a piece, in decibels.
pub fn level(samples: &[f32]) -> f32 {
    let power = samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32;
    decibels(power.sqrt())
}
impl Levels {
    pub fn of(take: &[f32], rate: u32) -> Option<Self> {
        // Opening the microphone often starts with a click or silence.
        let take = take.get(rate as usize / 5..)?;
        let step = (rate / 20) as usize;
        if step == 0 || take.len() < step * 10 {
            return None;
        }
        let mut all: Vec<_> = take.chunks_exact(step).map(level).collect();
        all.sort_by(f32::total_cmp);
        let high = take.iter().fold(0_f32, |a, b| a.max(b.abs()));
        // Cut waves stay at the limit, a single peak only touches it.
        let flat = |w: &[f32]| w.iter().all(|v| v.abs() > 0.985);
        Some(Self {
            peak: decibels(high),
            noise: all[all.len() / 10],
            voice: all[(all.len() - 1) * 9 / 10],
            clipped: take.windows(3).filter(|w| flat(w)).count() > 3,
        })
    }
}

/// The sound thread. It ends when this is dropped.
pub struct Sound {
    tx: Sender<Order>,
    pub knobs: Arc<Knobs>,
    board: Arc<Mutex<Board>>,
}
impl Sound {
    pub fn start(mail: Mail) -> Self {
        let (tx, rx) = mpsc::channel();
        let (knobs, board) = (Arc::new(Knobs::new()), Arc::<Mutex<Board>>::default());
        let sound = Self {
            tx,
            knobs: knobs.clone(),
            board: board.clone(),
        };
        if cfg!(test) {
            return sound;
        }
        std::thread::spawn(move || {
            let list = ends();
            lock(&board).ends = Some(list);
            mail.poke();
            // Only one thing sounds at a time.
            let mut stream: Option<Stream> = None;
            for order in rx {
                if stream.is_some() {
                    // Fade out before the stream goes, or it would click.
                    knobs.on.store(false, Relaxed);
                    std::thread::sleep(Duration::from_millis(90));
                }
                drop(stream.take());
                let made = match order {
                    Order::Quiet => None,
                    Order::Tone(id) => Some((tone(&id, &knobs, &board, &mail), Doing::Tone)),
                    Order::Record(id) => Some((record(&id, &board, &mail), Doing::Recording)),
                    Order::Play => Some((play(&board, &mail), Doing::Playing)),
                };
                if let Some((made, doing)) = made {
                    let made = made.and_then(|s| s.play().map(|()| s));
                    let mut b = lock(&board);
                    match made {
                        Ok(s) => {
                            b.doing = doing;
                            b.fault = None;
                            stream = Some(s)
                        }
                        Err(e) => {
                            b.doing = Doing::Nothing;
                            b.fault = Some(fault(&e))
                        }
                    }
                }
                mail.poke();
            }
        });
        sound
    }
    pub fn board(&self) -> MutexGuard<'_, Board> {
        lock(&self.board)
    }
    fn order(&self, o: Order, doing: Doing) {
        {
            let mut b = self.board();
            // What the button shows until the thread answers.
            b.doing = doing;
            b.fault = None;
        }
        let _ = self.tx.send(o);
    }
    pub fn tone(&self, id: &str) {
        self.order(Order::Tone(id.into()), Doing::Tone)
    }
    pub fn record(&self, id: &str) {
        self.order(Order::Record(id.into()), Doing::Recording)
    }
    pub fn play(&self) {
        self.board().at = 0;
        self.order(Order::Play, Doing::Playing)
    }
    pub fn quiet(&self) {
        self.order(Order::Quiet, Doing::Nothing)
    }
}
fn lock(b: &Mutex<Board>) -> MutexGuard<'_, Board> {
    b.lock().unwrap_or_else(|e| e.into_inner())
}
fn fault(e: &cpal::Error) -> Fault {
    match e.kind() {
        cpal::ErrorKind::PermissionDenied => Fault::Denied,
        cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated => Fault::Gone,
        cpal::ErrorKind::DeviceBusy => Fault::Busy,
        _ => Fault::Other(e.to_string()),
    }
}
/// ALSA lists every way to reach a card. One of each is enough.
fn plain(id: &str) -> bool {
    !cfg!(target_os = "linux")
        || ["alsa:default", "alsa:pipewire", "alsa:pulse"].contains(&id)
        || id.starts_with("alsa:sysdefault:")
}
fn ends() -> Vec<End> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    for records in [true, false] {
        let (list, first): (Vec<_>, _) = if records {
            let list = host.input_devices().map(Iterator::collect);
            (list.unwrap_or_default(), host.default_input_device())
        } else {
            let list = host.output_devices().map(Iterator::collect);
            (list.unwrap_or_default(), host.default_output_device())
        };
        // The default can be a stand-in with an ID of its own.
        let name = |d: &cpal::Device| d.description().ok().map(|d| d.name().to_owned());
        let first = first.as_ref().and_then(name);
        for d in list {
            let (Ok(id), Some(name)) = (d.id(), name(&d)) else {
                continue;
            };
            let id = id.to_string();
            let config = if records {
                d.default_input_config()
            } else {
                d.default_output_config()
            };
            if let Some(c) = config.ok().filter(|_| plain(&id)) {
                out.push(End {
                    first: first.as_ref() == Some(&name),
                    id,
                    name,
                    records,
                    rate: c.sample_rate(),
                    channels: c.channels(),
                })
            }
        }
    }
    out
}
type Made = Result<Stream, cpal::Error>;
fn device(id: &str) -> Result<cpal::Device, cpal::Error> {
    let gone = || cpal::Error::from(cpal::ErrorKind::DeviceNotAvailable);
    let id = id.parse()?;
    cpal::default_host().device_by_id(&id).ok_or_else(gone)
}
/// Runs a generic function for the sample format of a device.
macro_rules! typed {
    ($format:expr, $run:ident($($a:expr),*)) => {
        match $format {
            SampleFormat::F32 => $run::<f32>($($a),*),
            SampleFormat::I16 => $run::<i16>($($a),*),
            SampleFormat::I24 => $run::<I24>($($a),*),
            SampleFormat::I32 => $run::<i32>($($a),*),
            SampleFormat::U8 => $run::<u8>($($a),*),
            SampleFormat::F64 => $run::<f64>($($a),*),
            _ => Err(cpal::ErrorKind::UnsupportedConfig.into()),
        }
    };
}
/// Tells the window that a stream broke, for example because of the cable.
fn broken(board: &Arc<Mutex<Board>>, mail: &Mail) -> impl FnMut(cpal::Error) + Send + 'static {
    let (board, mail) = (board.clone(), mail.clone());
    move |e| {
        use cpal::ErrorKind::*;
        if !matches!(e.kind(), Xrun | RealtimeDenied | DeviceChanged) {
            let mut b = lock(&board);
            b.fault = Some(fault(&e));
            b.doing = Doing::Nothing;
            drop(b);
            mail.poke()
        }
    }
}
fn output<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mut next: impl FnMut() -> [f32; 2] + Send + 'static,
    error: impl FnMut(cpal::Error) + Send + 'static,
) -> Made {
    let channels = usize::from(config.channels).max(1);
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        for frame in data.chunks_mut(channels) {
            let v = next();
            // More than two channels: only the front pair plays.
            for (i, out) in frame.iter_mut().enumerate() {
                let v = match (channels, v) {
                    (1, [a, b]) => (a + b) * 0.5,
                    _ => v.get(i).copied().unwrap_or(0.),
                };
                *out = T::from_sample(v)
            }
        }
    };
    device.build_output_stream(config, fill, error, None)
}
fn tone(id: &str, knobs: &Arc<Knobs>, board: &Arc<Mutex<Board>>, mail: &Mail) -> Made {
    let device = device(id)?;
    let config = device.default_output_config()?;
    let rate = config.sample_rate() as f32;
    let (k, mut t) = (knobs.clone(), Tone::new());
    k.now.store(0, Relaxed);
    k.on.store(true, Relaxed);
    let next = move || {
        let v = t.next(&k, rate);
        k.now.store(t.hertz.to_bits(), Relaxed);
        v
    };
    let error = broken(board, mail);
    typed!(
        config.sample_format(),
        output(&device, config.config(), next, error)
    )
}
fn play(board: &Arc<Mutex<Board>>, mail: &Mail) -> Made {
    let gone = cpal::Error::from(cpal::ErrorKind::DeviceNotAvailable);
    let device = cpal::default_host().default_output_device().ok_or(gone)?;
    let config = device.default_output_config()?;
    let (take, rate) = {
        let b = lock(board);
        (b.take.clone(), b.rate)
    };
    let step = f64::from(rate) / f64::from(config.sample_rate());
    let (shared, poke, mut at, mut n) = (board.clone(), mail.clone(), 0_f64, 0_u32);
    let next = move || {
        let i = at as usize;
        let v = match (take.get(i), take.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * at.fract() as f32,
            _ => 0.,
        };
        at += step;
        n += 1;
        // The window needs the position only for a line that moves.
        if n.is_multiple_of(512)
            && let Ok(mut b) = shared.try_lock()
            && b.doing == Doing::Playing
        {
            b.at = i.min(take.len());
            if i >= take.len() {
                b.doing = Doing::Nothing;
                poke.poke()
            }
        }
        [v, v]
    };
    let error = broken(board, mail);
    typed!(
        config.sample_format(),
        output(&device, config.config(), next, error)
    )
}
fn input<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    board: Arc<Mutex<Board>>,
    error: impl FnMut(cpal::Error) + Send + 'static,
) -> Made
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    let most = config.sample_rate as usize * LONGEST;
    let keep = move |data: &[T], _: &cpal::InputCallbackInfo| {
        let mut b = lock(&board);
        for frame in data.chunks(channels) {
            if b.take.len() < most {
                let sum: f32 = frame.iter().map(|v| f32::from_sample(*v)).sum();
                b.take.push(sum / frame.len() as f32)
            }
        }
    };
    device.build_input_stream(config, keep, error, None)
}
fn record(id: &str, board: &Arc<Mutex<Board>>, mail: &Mail) -> Made {
    let device = device(id)?;
    let config = device.default_input_config()?;
    {
        let mut b = lock(board);
        b.take = Vec::with_capacity(config.sample_rate() as usize * LONGEST);
        b.rate = config.sample_rate();
        b.at = 0;
    }
    let error = broken(board, mail);
    typed!(
        config.sample_format(),
        input(&device, config.config(), board.clone(), error)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: f32 = 48_000.;
    fn run(t: &mut Tone, k: &Knobs, seconds: f32) -> Vec<[f32; 2]> {
        (0..(RATE * seconds) as usize)
            .map(|_| t.next(k, RATE))
            .collect()
    }
    /// Full waves in one channel, counted where they pass zero upwards.
    fn waves(v: &[[f32; 2]], side: usize) -> usize {
        v.windows(2)
            .filter(|w| w[0][side] <= 0. && w[1][side] > 0.)
            .count()
    }
    #[test]
    fn tones_have_their_pitch_and_side() {
        let k = Knobs::new();
        k.on.store(true, Relaxed);
        k.set(440., 60);
        k.right.store(false, Relaxed);
        let mut t = Tone::new();
        let v = run(&mut t, &k, 1.);
        assert!((438..=442).contains(&waves(&v, 0)));
        assert!(v.iter().all(|f| f[1] == 0.));
        // No jump that a loudspeaker would click with, also at the end.
        k.set(8000., 100);
        k.right.store(true, Relaxed);
        let mut v = v[v.len() - 1..].to_vec();
        v.extend(run(&mut t, &k, 0.3));
        k.on.store(false, Relaxed);
        v.extend(run(&mut t, &k, 0.3));
        let most = std::f32::consts::TAU * 8000. / RATE * 0.5;
        assert!(v.windows(2).all(|w| (w[0][0] - w[1][0]).abs() < most * 1.1));
        assert!(v.last().unwrap()[0].abs() < 1e-3);
    }
    #[test]
    fn a_sweep_covers_what_people_hear_and_then_stops() {
        let k = Knobs::new();
        k.on.store(true, Relaxed);
        k.set(1000., 100);
        k.sweep.store(true, Relaxed);
        let mut t = Tone::new();
        run(&mut t, &k, 0.1);
        assert!(t.hertz < 21.);
        run(&mut t, &k, SWEEP - 0.2);
        assert!(t.hertz > 19_000.);
        let v = run(&mut t, &k, 1.);
        assert!(v.last().unwrap()[0].abs() < 1e-3);
        for h in [20., 1000., 20_000.] {
            assert!((pitch(part(h)) / h - 1.).abs() < 1e-3);
        }
        // Quiet at the start and never at full scale.
        assert!(gain(0) == 0. && gain(40) < 0.02 && gain(100) <= 0.5);
    }
    #[test]
    fn recordings_get_an_honest_verdict() {
        let voice = |loud: f32, hiss: f32| -> Vec<f32> {
            let at = |i: usize| i as f32 / RATE;
            (0..RATE as usize * 3)
                .map(|i| {
                    let word = f32::from(u8::from(at(i) % 1. > 0.5)) * loud;
                    let noise = hiss * if i % 2 == 0 { 1. } else { -1. };
                    ((at(i) * 1300.).sin() * word + noise).clamp(-1., 1.)
                })
                .collect()
        };
        let of = |v: &[f32]| Levels::of(v, RATE as u32).unwrap();
        let good = of(&voice(0.4, 0.001));
        assert!(!good.clipped && (-61.0..-58.).contains(&good.noise));
        assert!((-13.0..-9.).contains(&good.voice), "{good:?}");
        assert!(of(&voice(2., 0.001)).clipped);
        let mute = of(&vec![0.; RATE as usize * 2]);
        assert!(mute.peak <= -99. && !mute.clipped);
        assert_eq!(Levels::of(&[0.; 100], 48_000), None);
        assert_eq!(Levels::of(&[], 0), None);
    }
}
