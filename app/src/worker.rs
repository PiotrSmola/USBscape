use super::*;
use std::thread;
pub enum Request {
    Refresh,
    Details(u64, Box<usb_core::Port>),
    Eject(String),
}
pub enum Event {
    Scan(Arc<Capture>, Arc<Snapshot>),
    Details(u64, String, Details),
    Progress(Progress),
    Finished(Result<Record, Failure>),
    Ejected,
    Error(String),
}
pub fn spawn(ctx: Context, events: Sender<Event>, replay: Option<Capture>) -> Sender<Request> {
    let (tx, rx) = mpsc::channel();
    if let Some(c) = replay {
        let _ = events.send(Event::Scan(Arc::new(c.clone()), Arc::new(c.decode(1))));
        return tx;
    }
    let hotplug = tx.clone();
    thread::spawn(move || {
        let (notify, changes) = mpsc::channel();
        let _watch = usb_core::watch(notify);
        let timeout = if _watch.is_some() {
            Duration::from_secs(3600)
        } else {
            Duration::from_secs(6)
        };
        loop {
            let outcome = changes.recv_timeout(timeout);
            if outcome.is_ok() {
                while changes.recv_timeout(Duration::from_millis(150)).is_ok() {}
            } else if _watch.is_some() {
                continue;
            } else if outcome == Err(mpsc::RecvTimeoutError::Disconnected) {
                thread::sleep(timeout)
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
            let event = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match request {
                Request::Refresh => {
                    generation += 1;
                    let c = usb_core::capture();
                    let s = c.decode(generation);
                    Event::Scan(Arc::new(c), Arc::new(s))
                }
                Request::Details(g, p) => match usb_core::details(&p) {
                    Ok(d) => Event::Details(g, p.key, d),
                    Err(_) => Event::Details(g, p.key, Details::default()),
                },
                Request::Eject(instance) => match usb_core::eject(&instance) {
                    Ok(()) => Event::Ejected,
                    Err(e) => Event::Error(format!("Eject · {e}")),
                },
            }))
            .unwrap_or_else(|_| Event::Error("USB".into()));
            if events.send(event).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    tx
}
impl App {
    pub fn start_test(&mut self, ctx: &Context, c: Consent) {
        if self.replay || self.bench.active.is_some() || !self.present(&c.target) || !c.checked {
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
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                disk_bench::run(&t.volume, profile, c.bytes, &stop, |p| {
                    let _ = tx.send(Event::Progress(p));
                    ctx.request_repaint();
                })
            }))
            .unwrap_or_else(|_| Err(Failure::Io("I/O".into())));
            let result = result.map(|r| {
                t.record.timestamp = storage::now();
                t.record.result = r;
                t.record
            });
            let _ = tx.send(Event::Finished(result));
            ctx.request_repaint();
        });
    }
}
