//! The event loop between the window library and eframe.
//!
//! A mouse can send 8000 reports a second. Eframe draws a new picture for each
//! of them that arrives in time, and once more for the raw report of the device,
//! even while the pointer is over another program. Nearly all of those pictures
//! look exactly like the one before. So here only those moves get through that
//! can change something, and one now and then in case something was overlooked.
use eframe::{AppCreator, EframeWinitApplication, NativeOptions, UserEvent};
use egui::{Context, Pos2, Rect, pos2};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::Mutex,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop},
    platform::run_on_demand::EventLoopExtRunOnDemand,
    window::WindowId,
};

/// The window hears about a moving pointer at least this often. Egui draws
/// three pictures for each piece of news.
const LATE: Duration = Duration::from_millis(400);
/// Moves without an effect are collected this long, instead of waking up for
/// each of them.
const NAP: Duration = Duration::from_millis(2);

/// What the window needs to know about the mouse.
#[derive(Default)]
pub struct Needs {
    /// The window on the screen, once it is ready.
    pub ctx: Option<Context>,
    /// Every move counts, everywhere or in some places.
    pub all: bool,
    pub places: Vec<Rect>,
    /// The raw reports of the device, for the test of a mouse.
    pub reports: bool,
}
impl Needs {
    /// Whether nothing changes when the pointer goes from one point to another.
    fn same(&self, from: Pos2, to: Pos2) -> bool {
        let Some(ctx) = self.ctx.as_ref().filter(|_| !self.all) else {
            return false;
        };
        if self
            .places
            .iter()
            .any(|r| r.contains(from) || r.contains(to))
        {
            return false;
        }
        // Egui also takes a click right next to a button.
        let near = ctx.style().interaction.interact_radius;
        let side = |r: Rect, p| (r.contains(p), r.distance_to_pos(p) <= near);
        ctx.viewport(|v| {
            let mut widgets = v.prev_pass.widgets.layers().flat_map(|(_, w)| w);
            !v.input.pointer.any_down()
                && widgets.all(|w| side(w.interact_rect, from) == side(w.interact_rect, to))
        })
    }
}
struct Pump<'a> {
    app: EframeWinitApplication<'a>,
    needs: Rc<RefCell<Needs>>,
    /// Where the window believes the pointer to be, and since when.
    known: Option<(Pos2, Instant)>,
    /// The latest move that was held back.
    held: Option<(WindowId, WindowEvent)>,
    nap: bool,
    reports: bool,
}
impl Pump<'_> {
    fn catch_up(&mut self, on: &ActiveEventLoop) {
        if let Some((id, event)) = self.held.take() {
            self.pass(on, id, event)
        }
    }
    fn pass(&mut self, on: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(p) = self.point(&event) {
            self.held = None;
            self.known = Some((p, Instant::now()))
        }
        self.app.window_event(on, id, event)
    }
    fn point(&self, event: &WindowEvent) -> Option<Pos2> {
        let WindowEvent::CursorMoved { position: p, .. } = event else {
            return None;
        };
        let scale = self.needs.borrow().ctx.as_ref()?.pixels_per_point();
        Some(pos2(p.x as f32 / scale, p.y as f32 / scale))
    }
}
impl ApplicationHandler<UserEvent> for Pump<'_> {
    fn window_event(&mut self, on: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // Linux tells about every move a second time, as numbers of the device.
        if matches!(event, WindowEvent::AxisMotion { .. }) {
            return;
        }
        if let Some((from, to)) = self.known.zip(self.point(&event)) {
            if self.needs.borrow().same(from.0, to) {
                self.held = Some((id, event));
                self.nap = true;
                return;
            }
        } else if !matches!(event, WindowEvent::RedrawRequested) {
            // A click or a turn of the wheel happens where the pointer is now.
            self.catch_up(on);
            if matches!(event, WindowEvent::CursorLeft { .. }) {
                self.known = None
            }
        }
        self.pass(on, id, event)
    }
    fn device_event(&mut self, on: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        if self.reports {
            self.app.device_event(on, id, event)
        }
    }
    fn about_to_wait(&mut self, on: &ActiveEventLoop) {
        let reports = self.needs.borrow().reports;
        if std::mem::replace(&mut self.reports, reports) != reports {
            on.listen_device_events(listen(reports))
        }
        if let (Some(_), Some((_, since))) = (&self.held, self.known) {
            let due = since + LATE;
            if due <= Instant::now() {
                self.catch_up(on)
            } else if !matches!(on.control_flow(), ControlFlow::Poll)
                && !matches!(on.control_flow(), ControlFlow::WaitUntil(t) if t < due)
            {
                on.set_control_flow(ControlFlow::WaitUntil(due))
            }
        }
        if std::mem::take(&mut self.nap) {
            std::thread::sleep(NAP)
        }
        self.app.about_to_wait(on)
    }
    fn resumed(&mut self, on: &ActiveEventLoop) {
        #[cfg(unix)]
        screen::look(on);
        self.app.resumed(on)
    }
    fn new_events(&mut self, on: &ActiveEventLoop, cause: StartCause) {
        self.app.new_events(on, cause)
    }
    fn user_event(&mut self, on: &ActiveEventLoop, event: UserEvent) {
        self.app.user_event(on, event)
    }
    fn suspended(&mut self, on: &ActiveEventLoop) {
        self.app.suspended(on)
    }
    fn exiting(&mut self, on: &ActiveEventLoop) {
        self.app.exiting(on)
    }
    fn memory_warning(&mut self, on: &ActiveEventLoop) {
        self.app.memory_warning(on)
    }
}
fn listen(reports: bool) -> DeviceEvents {
    if reports {
        DeviceEvents::WhenFocused
    } else {
        DeviceEvents::Never
    }
}
/// How many pictures a second the fastest screen shows.
#[cfg(unix)]
pub mod screen {
    use std::sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    };
    static HERTZ: AtomicU32 = AtomicU32::new(0);

    /// Position and size in pixels, and how many of them make a point.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    #[derive(Clone, Copy)]
    pub struct Screen {
        pub at: [i32; 2],
        pub size: [i32; 2],
        pub scale: f32,
    }
    static ALL: Mutex<Vec<Screen>> = Mutex::new(Vec::new());

    pub fn look(on: &super::ActiveEventLoop) {
        let all: Vec<_> = on.available_monitors().collect();
        let fast = all.iter().filter_map(|m| m.refresh_rate_millihertz()).max();
        HERTZ.store(fast.unwrap_or(0) / 1000, Relaxed);
        let main = on.primary_monitor();
        let mut found: Vec<_> = all.iter().map(|m| (main.as_ref() != Some(m), m)).collect();
        found.sort_by_key(|(other, _)| *other);
        if let Ok(mut all) = ALL.lock() {
            *all = found
                .into_iter()
                .map(|(_, m)| Screen {
                    at: m.position().into(),
                    size: [m.size().width as _, m.size().height as _],
                    scale: m.scale_factor() as _,
                })
                .collect()
        }
    }
    /// The main one first.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn all() -> Vec<Screen> {
        ALL.lock().map(|a| a.clone()).unwrap_or_default()
    }
    pub fn hertz() -> Option<u32> {
        Some(HERTZ.load(Relaxed)).filter(|h| *h > 1)
    }
}
/// Eframe only writes to the log why it had to close a window.
struct Reason(Mutex<Option<String>>);
static REASON: Reason = Reason(Mutex::new(None));
impl log::Log for Reason {
    fn enabled(&self, about: &log::Metadata<'_>) -> bool {
        about.level() == log::Level::Error
    }
    fn log(&self, record: &log::Record<'_>) {
        let text = record.args().to_string();
        if let Some(why) = text.strip_prefix("Exiting because of error: ")
            && let Ok(mut r) = self.0.lock()
        {
            *r = Some(why.into())
        }
    }
    fn flush(&self) {}
}
pub type Events = EventLoop<UserEvent>;
/// Waiting without a window, on the event loop of the system. A click on the
/// icon in the menu bar of a Mac arrives only there, and Wayland expects every
/// program to keep listening.
#[cfg(unix)]
pub mod idle {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    };
    use winit::event_loop::EventLoopProxy;

    pub static PROXY: Mutex<Option<EventLoopProxy<UserEvent>>> = Mutex::new(None);
    static ASLEEP: AtomicBool = AtomicBool::new(false);

    struct Idle<'a, T> {
        inbox: &'a Receiver<T>,
        end: Option<Instant>,
        got: Option<Result<T, RecvTimeoutError>>,
    }
    impl<T> ApplicationHandler<UserEvent> for Idle<'_, T> {
        fn resumed(&mut self, _: &ActiveEventLoop) {
            crate::platform::settle(None)
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
        fn about_to_wait(&mut self, on: &ActiveEventLoop) {
            // The loop can come around once more before it ends.
            if self.got.is_some() {
                return;
            }
            let got = match self.inbox.try_recv() {
                Ok(m) => Ok(m),
                Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
                Err(TryRecvError::Empty) => match self.end {
                    Some(t) if t <= Instant::now() => Err(RecvTimeoutError::Timeout),
                    Some(t) => return on.set_control_flow(ControlFlow::WaitUntil(t)),
                    None => return on.set_control_flow(ControlFlow::Wait),
                },
            };
            screen::look(on);
            self.got = Some(got);
            on.exit()
        }
    }
    pub fn wait<T>(
        events: &mut Events,
        inbox: &Receiver<T>,
        limit: Option<Duration>,
    ) -> Result<T, RecvTimeoutError> {
        let mut idle = Idle {
            inbox,
            end: limit.and_then(|d| Instant::now().checked_add(d)),
            got: None,
        };
        ASLEEP.store(true, SeqCst);
        let done = events.run_app_on_demand(&mut idle);
        ASLEEP.store(false, SeqCst);
        // Without an answer the connection to the screen is gone.
        idle.got
            .filter(|_| done.is_ok())
            .unwrap_or(Err(RecvTimeoutError::Disconnected))
    }
    /// A message is waiting.
    pub fn wake() {
        if ASLEEP.load(SeqCst)
            && let Ok(proxy) = PROXY.lock()
            && let Some(p) = proxy.as_ref()
        {
            // Any event will do. Eframe ignores this one if it comes too late.
            let _ = p.send_event(UserEvent::RequestRepaint {
                viewport_id: egui::ViewportId::ROOT,
                when: Instant::now(),
                cumulative_pass_nr: 0,
            });
        }
    }
}
pub fn events() -> Result<Events, String> {
    if log::set_logger(&REASON).is_ok() {
        log::set_max_level(log::LevelFilter::Error)
    }
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut builder = EventLoop::with_user_event();
    #[cfg(target_os = "macos")]
    if crate::arg("--background") {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false);
    }
    let events = builder.build();
    let events = events.map_err(|e| e.to_string())?;
    events.listen_device_events(listen(false));
    #[cfg(unix)]
    if let Ok(mut p) = idle::PROXY.lock() {
        *p = Some(events.create_proxy())
    }
    Ok(events)
}
/// Show one window until it closes.
pub fn show<'a>(
    events: &mut Events,
    options: NativeOptions,
    create: AppCreator<'a>,
    needs: Rc<RefCell<Needs>>,
) -> Result<(), String> {
    let mut pump = Pump {
        app: eframe::create_native("USBscape", options, create, events),
        needs,
        known: None,
        held: None,
        nap: false,
        reports: false,
    };
    let done = events.run_app_on_demand(&mut pump);
    let why = REASON.0.lock().ok().and_then(|mut r| r.take());
    done.map_err(|e| e.to_string()).and(why.map_or(Ok(()), Err))
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Id, Sense, vec2};

    #[test]
    fn a_move_without_effect_is_held_back() {
        let ctx = Context::default();
        let button = Rect::from_min_size(pos2(100., 100.), vec2(80., 30.));
        let frame = |events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600., 400.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.interact(button, Id::new("button"), Sense::click());
                });
            });
        };
        let mut needs = Needs::default();
        let (far, away) = (pos2(300., 300.), pos2(400., 200.));
        assert!(!needs.same(far, away), "no window yet");
        needs.ctx = Some(ctx.clone());
        frame(vec![]);
        assert!(needs.same(far, away));
        assert!(needs.same(button.center(), button.center() + vec2(20., 5.)));
        assert!(!needs.same(far, button.center()));
        assert!(!needs.same(far, button.left_top() - vec2(2., 0.)));
        needs.places = vec![Rect::from_center_size(away, vec2(50., 50.))];
        assert!(!needs.same(far, away));
        assert!(needs.same(far, far + vec2(10., 0.)));
        needs.all = true;
        assert!(!needs.same(far, far + vec2(10., 0.)));
        needs.all = false;
        // A drag needs every step.
        frame(vec![
            egui::Event::PointerMoved(far),
            egui::Event::PointerButton {
                pos: far,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        assert!(!needs.same(far, far + vec2(10., 0.)));
    }
}
