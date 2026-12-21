//! Threads that talk to the system. The UI only sees messages.
use super::*;
use std::{sync::Mutex, thread};

pub enum Request {
    Refresh,
    Details(u64, Box<usb_core::Port>),
    Eject {
        instance: String,
        name: String,
        drives: Vec<String>,
    },
}
pub enum Msg {
    Scan(Arc<Capture>, Arc<Snapshot>),
    Details(u64, String, Details),
    Progress(Progress),
    Finished(Result<Record, Failure>),
    Ejected(String),
    Busy {
        instance: String,
        name: String,
        drives: Vec<String>,
        programs: Vec<String>,
    },
    Error(String),
    #[cfg_attr(unix, allow(dead_code))]
    Do(Action),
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
        self.poke();
        ok
    }
    /// Redraw the open window.
    pub fn poke(&self) {
        if let Ok(guard) = self.window.lock()
            && let Some(ctx) = guard.as_ref()
        {
            ctx.request_repaint()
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
        for request in rx {
            let msg = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match request {
                Request::Refresh => {
                    generation += 1;
                    let c = usb_core::capture();
                    let s = c.decode(generation);
                    Msg::Scan(Arc::new(c), Arc::new(s))
                }
                Request::Details(g, p) => {
                    Msg::Details(g, p.key.clone(), usb_core::details(&p).unwrap_or_default())
                }
                Request::Eject {
                    instance,
                    name,
                    drives,
                } => match usb_core::eject(&instance) {
                    Ok(()) => Msg::Ejected(name),
                    Err(_) => {
                        let mut programs: Vec<_> =
                            drives.iter().flat_map(|d| usb_core::holders(d)).collect();
                        programs.sort();
                        programs.dedup();
                        Msg::Busy {
                            instance,
                            name,
                            drives,
                            programs,
                        }
                    }
                },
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
