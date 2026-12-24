//! What the tests of mice and keyboards learn from single events. Nothing here
//! knows about windows or the system, so all of it can be tested with numbers.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};

/// One event, with the USB vendor and product it came from.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    pub at: Instant,
    pub from: Option<(u16, u16)>,
    pub what: What,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Move([f32; 2]),
    /// Left, right, middle, back, forward.
    Button(usize, bool),
    /// Away from the person or towards them.
    Wheel(bool),
    /// Scan code of the first set, with 0xE000 for the extended keys.
    Key(u16, bool),
    /// The window went to the back, so releases can be missed.
    Away,
}
/// A contact that closes again this soon after it opened was not a finger.
pub const ECHO: Duration = Duration::from_millis(40);
/// Pauses longer than this end a movement.
const REST: Duration = Duration::from_millis(40);
const WINDOW: Duration = Duration::from_millis(100);
/// Rates that mice are sold with.
pub const RATES: [u32; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

/// How often a mouse reports. Only movement counts, a resting mouse is silent.
#[derive(Default)]
pub struct Pace {
    start: Option<Instant>,
    last: Option<Instant>,
    count: u32,
    /// Reports per second in every tenth of a second of movement.
    pub rates: VecDeque<f32>,
    pub total: u64,
    pub gap: Duration,
    /// The latest movements, for the trace.
    pub trail: VecDeque<[f32; 2]>,
}
impl Pace {
    fn add(&mut self, at: Instant, by: [f32; 2]) {
        self.total += 1;
        self.trail.push_back(by);
        if self.trail.len() > 160 {
            self.trail.pop_front();
        }
        let gap = self.last.map(|t| at.saturating_duration_since(t));
        self.last = Some(at);
        let (Some(start), Some(gap)) = (self.start, gap.filter(|g| *g < REST)) else {
            self.start = Some(at);
            self.count = 0;
            return;
        };
        self.count += 1;
        self.gap = self.gap.max(gap);
        let all = at.saturating_duration_since(start);
        if all >= WINDOW {
            self.rates.push_back(self.count as f32 / all.as_secs_f32());
            if self.rates.len() > 600 {
                self.rates.pop_front();
            }
            self.start = Some(at);
            self.count = 0;
        }
    }
    /// The rate right now, if the mouse moves.
    pub fn live(&self, now: Instant) -> Option<f32> {
        let last = self.last?;
        let fresh = now.saturating_duration_since(last) < Duration::from_millis(250);
        self.rates.back().copied().filter(|_| fresh)
    }
    /// What the mouse reaches while it moves fast. A single lucky window does
    /// not count.
    pub fn top(&self) -> Option<f32> {
        if self.rates.len() < 5 {
            return None;
        }
        let mut all: Vec<_> = self.rates.iter().copied().collect();
        all.sort_by(f32::total_cmp);
        Some(all[(all.len() - 1) * 9 / 10])
    }
    pub fn average(&self) -> f32 {
        self.rates.iter().sum::<f32>() / self.rates.len().max(1) as f32
    }
    /// Share of the time close to the top.
    pub fn steady(&self) -> f32 {
        let Some(top) = self.top() else { return 0. };
        let near = self.rates.iter().filter(|r| **r >= top * 0.9).count();
        near as f32 / self.rates.len() as f32
    }
}
/// The usual rate that a measured one stands for.
pub fn usual(rate: f32) -> Option<u32> {
    let near = |r: &&u32| (rate / **r as f32 - 1.).abs() < 0.13;
    RATES.iter().find(near).copied()
}

#[derive(Default, Clone)]
pub struct Button {
    pub down: bool,
    pub clicks: u32,
    pub doubles: u32,
    /// Presses that the switch made up.
    pub echoes: u32,
    pub fastest: Option<Duration>,
    pressed: Option<Instant>,
    released: Option<Instant>,
    /// The press before was the second half of a double click.
    paired: bool,
}
#[derive(Default)]
pub struct Clicks {
    pub buttons: [Button; 5],
    /// Wheel steps away and towards.
    pub wheel: [u32; 2],
    /// Time since the press before, and whether it was an echo.
    pub gaps: VecDeque<(Duration, bool)>,
}
impl Clicks {
    fn add(&mut self, i: usize, down: bool, at: Instant, limit: Duration) {
        let Some(b) = self.buttons.get_mut(i) else {
            return;
        };
        if b.down == down {
            return;
        }
        b.down = down;
        if !down {
            b.released = Some(at);
            return;
        }
        b.clicks += 1;
        let since = |t: Option<Instant>| t.map(|t| at.saturating_duration_since(t));
        let echo = since(b.released).is_some_and(|d| d < ECHO);
        if let Some(gap) = since(b.pressed) {
            if gap <= Duration::from_secs(2) {
                self.gaps.push_back((gap, echo));
                if self.gaps.len() > 40 {
                    self.gaps.pop_front();
                }
            }
            if echo {
                b.echoes += 1;
                b.paired = false;
            } else if gap <= limit && !b.paired {
                b.doubles += 1;
                b.paired = true;
                b.fastest = Some(b.fastest.map_or(gap, |f| f.min(gap)));
            } else {
                b.paired = false
            }
        }
        b.pressed = Some(at);
    }
}

#[derive(Default)]
pub struct Keys {
    pub down: BTreeSet<u16>,
    pub seen: BTreeSet<u16>,
    /// The most keys at once, and which.
    pub most: BTreeSet<u16>,
    /// Keys that typed twice for one press, and how often.
    pub echoes: BTreeMap<u16, u32>,
    released: BTreeMap<u16, Instant>,
    /// Which of `COMBOS` were seen as a whole.
    pub combos: [bool; COMBOS.len()],
    /// Since when Escape is held.
    pub escape: Option<Instant>,
}
/// Keys that games want at the same time. Cheap keyboards lose some of them.
pub const COMBOS: [(&str, &[u16]); 6] = [
    ("Shift + W + A + Space", &[0x2a, 0x11, 0x1e, 0x39]),
    ("Ctrl + W + D + R", &[0x1d, 0x11, 0x20, 0x13]),
    ("Q + W + E + R", &[0x10, 0x11, 0x12, 0x13]),
    ("A + S + D + F", &[0x1e, 0x1f, 0x20, 0x21]),
    ("Z + X + C + V", &[0x2c, 0x2d, 0x2e, 0x2f]),
    ("↑ + ← + Space", &[0xe048, 0xe04b, 0x39]),
];
impl Keys {
    fn add(&mut self, code: u16, down: bool, at: Instant) {
        if !down {
            self.down.remove(&code);
            self.released.insert(code, at);
            if code == 1 {
                self.escape = None
            }
            return;
        }
        // Held keys repeat.
        if !self.down.insert(code) {
            return;
        }
        if code == 1 {
            self.escape = Some(at)
        }
        self.seen.insert(code);
        let before = self.released.get(&code);
        if before.is_some_and(|t| at.saturating_duration_since(*t) < ECHO) {
            *self.echoes.entry(code).or_default() += 1
        }
        if self.down.len() > self.most.len() {
            self.most = self.down.clone()
        }
        for (done, (_, keys)) in self.combos.iter_mut().zip(COMBOS) {
            *done |= keys.iter().all(|k| self.down.contains(k))
        }
    }
}

/// Everything from the chosen device since the test began.
#[derive(Default)]
pub struct Input {
    /// Only this vendor and product. Without it any device counts.
    pub only: Option<(u16, u16)>,
    /// Events of other devices that were left out.
    pub others: u64,
    pub pace: Pace,
    pub clicks: Clicks,
    pub keys: Keys,
    /// The latest press of a key and of a button.
    pub key: Option<Instant>,
    pub button: Option<Instant>,
}
impl Input {
    /// `limit` is the longest pause in a double click, `inside` says whether
    /// the pointer is where clicks count.
    pub fn take(&mut self, tap: Tap, limit: Duration, inside: bool) {
        if tap.what == What::Away {
            self.keys.down.clear();
            self.keys.escape = None;
            self.clicks.buttons.iter_mut().for_each(|b| b.down = false);
            return;
        }
        if self.only.is_some() && self.only != tap.from {
            self.others += 1;
            return;
        }
        match tap.what {
            What::Move(by) => self.pace.add(tap.at, by),
            What::Button(i, down) => {
                // The release counts everywhere, or a button would hang.
                if inside || !down {
                    self.clicks.add(i, down, tap.at, limit)
                }
                if down && inside {
                    self.button = Some(tap.at)
                }
            }
            What::Wheel(up) if inside => self.clicks.wheel[usize::from(!up)] += 1,
            What::Key(code, down) => {
                let fresh = down && !self.keys.down.contains(&code);
                self.keys.add(code, down, tap.at);
                if fresh {
                    self.key = Some(tap.at)
                }
            }
            _ => {}
        }
    }
}

/// How fast a person answers a signal.
#[derive(Default)]
pub struct React {
    pub phase: Phase,
    pub times: Vec<Duration>,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Phase {
    #[default]
    Rest,
    /// The signal comes at this moment.
    Wait(Instant),
    Go(Instant),
    /// Pressed before the signal.
    Early,
}
impl React {
    /// A press. `chance` from 0 to 255 makes the next pause unpredictable.
    pub fn press(&mut self, at: Instant, chance: u8) {
        self.phase = match self.phase {
            Phase::Wait(due) if at < due => Phase::Early,
            // Between the moment and its first picture nobody can have seen it.
            Phase::Wait(_) => Phase::Early,
            Phase::Go(since) => {
                self.times.push(at.saturating_duration_since(since));
                Phase::Rest
            }
            Phase::Rest | Phase::Early => {
                Phase::Wait(at + Duration::from_millis(1200 + u64::from(chance) * 9))
            }
        }
    }
    /// Called for every picture. True while the signal is on.
    pub fn show(&mut self, now: Instant) -> bool {
        if let Phase::Wait(due) = self.phase
            && now >= due
        {
            self.phase = Phase::Go(now)
        }
        matches!(self.phase, Phase::Go(_))
    }
    pub fn middle(&self) -> Option<Duration> {
        let mut all = self.times.clone();
        all.sort();
        all.get(all.len().checked_sub(1)? / 2).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LIMIT: Duration = Duration::from_millis(500);
    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn the_rate_is_what_the_mouse_sends_and_not_the_pauses() {
        for hertz in [125_u32, 500, 1000, 8000] {
            let mut p = Pace::default();
            let mut at = Instant::now();
            for _ in 0..4 {
                for _ in 0..hertz / 2 {
                    p.add(at, [1., 0.]);
                    at += Duration::from_secs(1) / hertz;
                }
                // The hand rests, which says nothing about the mouse.
                at += Duration::from_secs(1);
            }
            let top = p.top().unwrap();
            assert_eq!(usual(top), Some(hertz), "{top}");
            assert!((p.average() - top).abs() < top * 0.02);
            assert!(p.steady() > 0.95 && p.gap < REST);
            assert_eq!(p.live(at), None);
        }
        assert_eq!(usual(700.), None);
        assert_eq!(Pace::default().top(), None);
    }
    #[test]
    fn double_clicks_and_worn_switches_differ() {
        let mut c = Clicks::default();
        let start = Instant::now();
        let mut at = start;
        let mut click = |c: &mut Clicks, pause: u32, hold: u32| {
            at += MS * pause;
            c.add(0, true, at, LIMIT);
            at += MS * hold;
            c.add(0, false, at, LIMIT);
        };
        // A double click, a slow single one, then three quick ones.
        click(&mut c, 0, 70);
        click(&mut c, 80, 60);
        click(&mut c, 900, 60);
        for _ in 0..3 {
            click(&mut c, 700, 60)
        }
        let b = &c.buttons[0];
        assert_eq!((b.clicks, b.doubles, b.echoes), (6, 1, 0));
        assert_eq!(b.fastest, Some(MS * 150));
        // One press that the switch reports twice.
        click(&mut c, 900, 50);
        click(&mut c, 12, 40);
        let b = &c.buttons[0];
        assert_eq!((b.clicks, b.doubles, b.echoes), (8, 1, 1));
        assert!(c.gaps.back().unwrap().1);
        c.add(9, true, start, LIMIT);
    }
    #[test]
    fn keyboards_show_how_many_keys_they_can_hold() {
        let mut input = Input::default();
        let start = Instant::now();
        let mut key = |code, down, ms: u32| {
            let tap = Tap {
                at: start + MS * ms,
                from: None,
                what: What::Key(code, down),
            };
            input.take(tap, LIMIT, false);
            (input.keys.most.len(), input.keys.combos[0])
        };
        key(0x2a, true, 0);
        key(0x11, true, 5);
        // Repeats of a held key are not presses.
        key(0x11, true, 500);
        assert_eq!(key(0x1e, true, 510), (3, false));
        assert_eq!(key(0x39, true, 520), (4, true));
        key(0x39, false, 600);
        key(0x39, true, 611);
        assert_eq!(input.keys.echoes.get(&0x39), Some(&1));
        assert_eq!((input.keys.down.len(), input.keys.seen.len()), (4, 4));
        let away = Tap {
            at: start,
            from: None,
            what: What::Away,
        };
        input.take(away, LIMIT, false);
        assert!(input.keys.down.is_empty() && input.keys.most.len() == 4);
    }
    #[test]
    fn only_the_chosen_device_counts() {
        let mut input = Input {
            only: Some((1, 2)),
            ..Default::default()
        };
        let mut tap = Tap {
            at: Instant::now(),
            from: Some((1, 3)),
            what: What::Move([1., 1.]),
        };
        input.take(tap, LIMIT, true);
        assert_eq!((input.others, input.pace.total), (1, 0));
        tap.from = Some((1, 2));
        input.take(tap, LIMIT, true);
        assert_eq!(input.pace.total, 1);
        tap.what = What::Button(0, true);
        input.take(tap, LIMIT, false);
        assert_eq!(input.clicks.buttons[0].clicks, 0);
        input.take(tap, LIMIT, true);
        assert_eq!(input.clicks.buttons[0].clicks, 1);
    }
    #[test]
    fn guessing_is_not_reacting() {
        let mut r = React::default();
        let start = Instant::now();
        r.press(start, 0);
        let Phase::Wait(due) = r.phase else { panic!() };
        assert!(!r.show(start + MS * 100));
        r.press(start + MS * 300, 9);
        assert_eq!((r.phase, r.times.len()), (Phase::Early, 0));
        r.press(start, 0);
        assert!(r.show(due));
        r.press(due + MS * 230, 0);
        assert_eq!((r.phase, r.middle()), (Phase::Rest, Some(MS * 230)));
        r.times.extend([MS * 100, MS * 900]);
        assert_eq!(r.middle(), Some(MS * 230));
    }
}
