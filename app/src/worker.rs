//! Threads that talk to the system. The UI only sees messages.
use super::*;
use std::{sync::Mutex, thread};

pub enum Request {
    Refresh,
    Details(u64, Box<usb_core::Port>),
    Eject(Eject),
}
/// Something to let go of before it is unplugged.
#[derive(Clone, Debug)]
pub struct Eject {
    pub instance: String,
    pub name: String,
    pub drives: Vec<String>,
    /// Only the card, its reader stays.
    pub card: bool,
}
pub enum Msg {
    Scan(Arc<Capture>, Arc<Snapshot>),
    Details(u64, String, Details),
    /// Free bytes on drives where that changed.
    Free(Vec<(String, u64)>),
    Progress(Progress),
    Finished(Result<Record, Failure>),
    Ejected(Eject),
    /// And the programs that hold it.
    Busy(Eject, Vec<String>),
    /// What a disk says about itself, by the key of the disk.
    Health(String, Box<health::Answer>),
    Error(String),
    Do(Action),
    /// The port of a notification or of a line in the menu, and whether to test.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Answer(String, bool),
}
/// Sends messages and wakes whichever window is open. With no window the main
/// thread waits on the channel itself.
#[derive(Clone)]
pub struct Mail {
    pub tx: Sender<Msg>,
    pub window: Arc<Mutex<Option<Context>>>,
}
impl Mail {
    pub fn new() -> (Self, Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        let window = Arc::default();
        (Self { tx, window }, rx)
    }
    pub fn send(&self, m: Msg) -> bool {
        let ok = self.tx.send(m).is_ok();
        crate::platform::wake();
        self.window(|ctx| ctx.request_repaint());
        ok
    }
    /// Draw the open window once more. Egui answers a plain request with two
    /// pictures, too many for something that comes many times a second.
    pub fn poke(&self) {
        self.window(|ctx| ctx.request_repaint_after(Duration::from_millis(1)))
    }
    fn window(&self, tell: impl FnOnce(&Context)) {
        if let Ok(guard) = self.window.lock()
            && let Some(ctx) = guard.as_ref()
        {
            tell(ctx)
        }
    }
}
pub fn spawn(mail: Mail, replay: Option<Capture>) -> Sender<Request> {
    let (tx, rx) = mpsc::channel();
    if let Some(c) = replay {
        mail.send(Msg::Scan(Arc::new(c.clone()), Arc::new(c.decode(1))));
        return tx;
    }
    let hotplug = tx.clone();
    thread::spawn(move || {
        let (notify, changes) = mpsc::channel();
        let watch = usb_core::watch(notify);
        loop {
            if watch.is_some() && changes.recv().is_ok() {
                while changes.recv_timeout(Duration::from_millis(150)).is_ok() {}
            } else {
                // Poll slowly if registration failed or the event stream ended.
                thread::sleep(Duration::from_secs(6))
            }
            if hotplug.send(Request::Refresh).is_err() {
                break;
            }
        }
    });
    let _ = tx.send(Request::Refresh);
    thread::spawn(move || {
        let mut generation = 0;
        // What every drive had left when it was last looked at.
        let mut left: Vec<(String, [u64; 2])> = Vec::new();
        // Slots for cards, and what was in them.
        let mut slots: Vec<String> = Vec::new();
        let mut inside = usb_core::media(&slots);
        loop {
            let request = match rx.recv_timeout(Duration::from_secs(3)) {
                Ok(r) => r,
                Err(RecvTimeoutError::Timeout) if usb_core::media(&slots) != inside => {
                    Request::Refresh
                }
                Err(RecvTimeoutError::Timeout) => {
                    let seen = mail.window.lock().is_ok_and(|w| w.is_some());
                    if !seen || left.is_empty() {
                        continue;
                    }
                    let mut news = Vec::new();
                    for (drive, old) in &mut left {
                        // Another size means that something else is mounted there.
                        if let Some(now) = usb_core::free_space(drive)
                            && now[1] == old[1]
                            && now[0] != old[0]
                        {
                            *old = now;
                            news.push((drive.clone(), now[0]))
                        }
                    }
                    if !news.is_empty() && !mail.send(Msg::Free(news)) {
                        break;
                    }
                    continue;
                }
                Err(_) => break,
            };
            let msg = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match request {
                Request::Refresh => {
                    generation += 1;
                    // Looked at first, so that a card put in meanwhile is not
                    // missed.
                    inside = usb_core::media(&slots);
                    let c = usb_core::capture();
                    let s = c.decode(generation);
                    let now = s.slots();
                    if now != slots {
                        inside = usb_core::media(&now);
                        slots = now;
                    }
                    let drives = s.volumes();
                    left = drives
                        .iter()
                        .map(|v| (v.2.drive.clone(), [v.2.free, v.2.total]))
                        .collect();
                    Msg::Scan(Arc::new(c), Arc::new(s))
                }
                Request::Details(g, p) => {
                    Msg::Details(g, p.key.clone(), usb_core::details(&p).unwrap_or_default())
                }
                Request::Eject(e) => {
                    let done = if e.card {
                        usb_core::eject_card(&e.drives).is_ok()
                    } else {
                        usb_core::eject(&e.instance).is_ok()
                    };
                    if done {
                        Msg::Ejected(e)
                    } else {
                        let holders = e.drives.iter().flat_map(|d| usb_core::holders(d));
                        let mut programs: Vec<_> = holders.collect();
                        programs.sort();
                        programs.dedup();
                        Msg::Busy(e, programs)
                    }
                }
            }))
            .unwrap_or_else(|_| Msg::Error("USB".into()));
            if !mail.send(msg) {
                break;
            }
        }
    });
    tx
}
impl App {
    pub fn start_test(&mut self, c: Consent) {
        if self.bench.active.is_some()
            || !c.checked
            || !self.present(&c.target)
            || self.replay && !self.demo
        {
            return;
        }
        let mut t = c.target;
        let profile = t.record.result.profile;
        if profile.raw() && t.record.name != c.typed {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.bench.active = Some((t.clone(), stop.clone()));
        self.bench.error = None;
        self.bench.samples.clear();
        self.bench.progress = None;
        self.bench.result = None;
        let mail = self.mail.clone();
        if self.demo {
            thread::spawn(move || demo::measure(t, &stop, &mail));
            return;
        }
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                disk_bench::run(&t.volume, profile, c.bytes, &stop, |p| {
                    mail.send(Msg::Progress(p));
                })
            }))
            .unwrap_or_else(|_| Err(Failure::Io("I/O".into())));
            mail.send(Msg::Finished(result.map(|r| {
                t.record.timestamp = storage::now();
                t.record.result = r;
                t.record
            })));
        });
    }
}
