//! The engine: one thread that owns the virtual pad.
//!
//! It blocks on a channel and wakes for a message (key, UI change, the hook's
//! twice-a-second resync), the next automation deadline, a look at whether the
//! controller is still there, or the next try to plug one in. The final report is
//! the union of the on-screen pad, a phone, mapped keys and automation, so disabling a
//! source releases whatever it held. Disconnect and exit send a neutral report
//! and unplug the pad; stop releases everything but leaves it plugged in.

use crate::config::{Config, Control};
use crate::hook::Hook;
use crate::keys;
use crate::pad::{self, ConnectError, Controller, Output, Plug};
use crate::phone::{self, Report};
use rand::Rng;
use std::collections::VecDeque;
use std::cell::Cell;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

const MAX_LOG: usize = 120;
const FULL: f32 = 32767.0;
/// The wait between tries to plug in a controller starts at RETRY_MIN and doubles up to RETRY_MAX.
const RETRY_MIN: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// How often to look whether an idle controller is still there.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// A stick that moves changes the report all the time. The window need not show each one: it may
/// lie behind a game.
const SHOW_WITHIN: Duration = Duration::from_millis(50);

/// Pad state set by the on-screen controller. Stick Y is positive when up.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Screen {
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
}

pub enum Msg {
    Key { vk: u32, down: bool },
    Screen(Screen),
    SetConfig(Box<Config>),
    SetKeyboard(bool),
    SetAutomation(bool),
    /// Opens or closes the phone link.
    SetPhone(bool),
    /// From the phone link with that number: an old one may still have something in the queue.
    Phone(u32, Report),
    /// The next key press is reported back as `Status::captured` instead of being
    /// used. The stop key still stops; it is reported as Esc, which cancels.
    Capture(bool),
    Stop,
    Connect,
    Disconnect,
    Note { level: &'static str, text: String },
    /// Sent by the hook watchdog: re-read the real key state.
    Resync,
    Shutdown,
}

#[derive(Clone, Default)]
pub struct Status {
    pub connected: bool,
    /// No controller yet, but the engine keeps trying.
    pub retrying: bool,
    pub driver_missing: bool,
    /// Why the last try to plug the controller in failed.
    pub connect_error: Option<String>,
    /// When everything was last stopped, so that the window can say so.
    pub stopped: Option<Instant>,
    pub user_index: Option<u32>,
    pub keyboard_on: bool,
    pub automation_on: bool,
    /// The phone link, while it is open.
    pub phone: Option<PhoneLink>,
    /// Why it could not be opened.
    pub phone_error: Option<String>,
    /// When each timed action presses next; None while it is off or being held.
    pub next: Vec<Option<Instant>>,
    pub hook_failed: bool,
    pub output: Output,
    pub captured: Option<u32>,
    pub log: VecDeque<String>,
}

/// How a phone gets in.
#[derive(Clone, Debug, PartialEq)]
pub struct PhoneLink {
    pub port: u16,
    pub code: String,
    /// A phone plays now.
    pub playing: bool,
}

/// What the window says about the controller.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Link {
    Connected,
    NoDriver,
    /// None yet, or it was lost; the engine keeps trying.
    Connecting,
    /// The user unplugged it.
    Unplugged,
}

impl Status {
    pub fn link(&self) -> Link {
        match (self.connected, self.driver_missing, self.retrying) {
            (true, ..) => Link::Connected,
            (_, true, _) => Link::NoDriver,
            (_, _, true) => Link::Connecting,
            _ => Link::Unplugged,
        }
    }
}

pub struct Engine {
    tx: Sender<Msg>,
    status: Arc<Mutex<Status>>,
    handle: Option<JoinHandle<()>>,
    done: Receiver<()>,
}

impl Engine {
    pub fn start(config: Config, ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = Arc::clone(&status);
        let hook_tx = tx.clone();
        let (done_tx, done) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                Core::new(config, shared, ctx, pad::driver(), hook_tx).run(rx);
                let _ = done_tx.send(());
            })
            .ok();
        Self { tx, status, handle, done }
    }

    pub fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
    }

    /// Copy of the current status. Takes (clears) the captured key.
    pub fn snapshot(&self) -> Status {
        let mut s = self.status.lock().unwrap_or_else(|e| e.into_inner());
        let copy = s.clone();
        s.captured = None;
        copy
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Shutdown);
        // Bounded wait: a wedged driver call must not freeze the window on close.
        let finished = self.done.recv_timeout(Duration::from_secs(2)).is_ok();
        if let Some(handle) = self.handle.take() {
            if finished {
                let _ = handle.join();
            }
        }
    }
}

#[derive(Default)]
struct AutoRt {
    next: Option<Instant>,
    release: Option<Instant>,
}

/// The part of the status that changes on its own, to see whether the window needs to know.
#[derive(Clone, Copy, PartialEq)]
struct Published {
    output: Output,
    keyboard_on: bool,
    automation_on: bool,
    retrying: bool,
}

struct Core {
    cfg: Config,
    bindings: Vec<(u32, Control)>,
    hotkeys: [Option<u32>; 3], // keyboard, automation, stop
    pressed: [bool; 256],
    screen: Screen,
    /// The link to a phone, its number, and what the phone holds.
    link: Option<phone::Link>,
    link_count: u32,
    phone: Screen,
    /// Where the link listens.
    link_at: IpAddr,
    keyboard_on: bool,
    automation_on: bool,
    auto: Vec<AutoRt>,
    plug: Plug,
    pad: Option<Box<dyn Controller>>,
    /// When to plug in a controller. None: one is plugged in, or the user unplugged it.
    next_try: Option<Instant>,
    /// Failed tries and losses since a controller last proved to work.
    failed: u32,
    had_pad: bool,
    /// When to look whether the controller is still there.
    check_at: Instant,
    last_sent: Output,
    capture: bool,
    /// The key that was just captured: ignored until it is released.
    swallowed: Option<u32>,
    published: Option<Published>,
    touched: Cell<bool>,
    status: Arc<Mutex<Status>>,
    ctx: eframe::egui::Context,
    /// To ourselves, for the keyboard listener and the phone link.
    tx: Sender<Msg>,
}

fn clock() -> String {
    // SAFETY: GetLocalTime only writes into the SYSTEMTIME we pass.
    let st = unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        st
    };
    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
}

/// Sums everything that is held, then keeps each stick inside the unit circle.
#[derive(Default)]
struct Accum {
    out: Output,
    l: (f32, f32),
    r: (f32, f32),
}

impl Accum {
    fn add_screen(&mut self, s: &Screen) {
        self.l.0 += s.lx * FULL;
        self.l.1 += s.ly * FULL;
        self.r.0 += s.rx * FULL;
        self.r.1 += s.ry * FULL;
        self.out.buttons |= s.buttons;
        self.out.lt = self.out.lt.max(s.lt);
        self.out.rt = self.out.rt.max(s.rt);
    }

    fn press(&mut self, c: Control) {
        let b = &mut self.out.buttons;
        match c {
            Control::LeftUp => self.l.1 += FULL,
            Control::LeftDown => self.l.1 -= FULL,
            Control::LeftLeft => self.l.0 -= FULL,
            Control::LeftRight => self.l.0 += FULL,
            Control::RightUp => self.r.1 += FULL,
            Control::RightDown => self.r.1 -= FULL,
            Control::RightLeft => self.r.0 -= FULL,
            Control::RightRight => self.r.0 += FULL,
            Control::DpadUp => *b |= pad::DPAD_UP,
            Control::DpadDown => *b |= pad::DPAD_DOWN,
            Control::DpadLeft => *b |= pad::DPAD_LEFT,
            Control::DpadRight => *b |= pad::DPAD_RIGHT,
            Control::A => *b |= pad::BTN_A,
            Control::B => *b |= pad::BTN_B,
            Control::X => *b |= pad::BTN_X,
            Control::Y => *b |= pad::BTN_Y,
            Control::Lb => *b |= pad::LB,
            Control::Rb => *b |= pad::RB,
            Control::Lt => self.out.lt = 255,
            Control::Rt => self.out.rt = 255,
            Control::Back => *b |= pad::BACK,
            Control::Start => *b |= pad::START,
            Control::L3 => *b |= pad::L3,
            Control::R3 => *b |= pad::R3,
        }
    }

    fn finish(mut self) -> Output {
        let (lx, ly) = circle(self.l);
        let (rx, ry) = circle(self.r);
        self.out.lx = lx;
        self.out.ly = ly;
        self.out.rx = rx;
        self.out.ry = ry;
        self.out
    }
}

fn circle((x, y): (f32, f32)) -> (i16, i16) {
    let mag = x.hypot(y);
    let k = if mag > FULL { FULL / mag } else { 1.0 };
    ((x * k).round() as i16, (y * k).round() as i16)
}

fn delay(a: &crate::config::AutoAction) -> Duration {
    let lo = a.min_secs.max(crate::config::SECS.0);
    let hi = a.max_secs.max(lo);
    let secs = if a.random && hi > lo { rand::thread_rng().gen_range(lo..=hi) } else { lo };
    Duration::from_secs_f32(secs)
}

impl Core {
    fn new(cfg: Config, status: Arc<Mutex<Status>>, ctx: eframe::egui::Context, plug: Plug, tx: Sender<Msg>) -> Self {
        let mut core = Self {
            cfg: Config::default(),
            bindings: Vec::new(),
            hotkeys: [None; 3],
            pressed: [false; 256],
            screen: Screen::default(),
            link: None,
            link_count: 0,
            phone: Screen::default(),
            link_at: Ipv4Addr::UNSPECIFIED.into(),
            keyboard_on: cfg.keyboard_on_at_start,
            automation_on: cfg.automation_on_at_start,
            auto: Vec::new(),
            plug,
            pad: None,
            next_try: Some(Instant::now()),
            failed: 0,
            had_pad: false,
            check_at: Instant::now(),
            last_sent: Output::default(),
            capture: false,
            swallowed: None,
            published: None,
            touched: Cell::new(true),
            status,
            ctx,
            tx,
        };
        core.apply_config(cfg);
        core
    }

    fn apply_config(&mut self, cfg: Config) {
        self.bindings = cfg
            .bindings
            .iter()
            .filter_map(|b| keys::vk_from_name(&b.key).map(|vk| (vk, b.control)))
            .collect();
        self.hotkeys = cfg.hotkeys().map(|name| keys::vk_from_name(name));
        // Keep the countdown of every action that was not edited.
        let old_actions = std::mem::take(&mut self.cfg.actions);
        let mut old_rt = std::mem::take(&mut self.auto);
        let other_pad = self.cfg.ps4_pad != cfg.ps4_pad;
        self.cfg = cfg;
        let now = Instant::now();
        if other_pad && self.pad.is_some() {
            self.disconnect("Changing its type");
            self.next_try = Some(now);
        }
        let on = self.automation_on;
        self.touched.set(true); // the countdowns may change
        self.auto = self
            .cfg
            .actions
            .iter()
            .map(|a| match old_actions.iter().position(|old| old == a).and_then(|i| old_rt.get_mut(i)) {
                Some(rt) => std::mem::take(rt),
                _ => AutoRt {
                    next: (on && a.enabled).then(|| now + delay(a)),
                    release: None,
                },
            })
            .collect();
    }

    fn schedule_all(&mut self, now: Instant) {
        self.auto = self
            .cfg
            .actions
            .iter()
            .map(|a| AutoRt {
                next: (self.automation_on && a.enabled).then(|| now + delay(a)),
                release: None,
            })
            .collect();
    }

    fn log(&self, level: &str, text: impl AsRef<str>) {
        let line = format!("{} {:<5} {}", clock(), level, text.as_ref());
        self.edit(|s| {
            if s.log.len() == MAX_LOG {
                s.log.pop_front();
            }
            s.log.push_back(line);
        });
    }

    fn edit(&self, f: impl FnOnce(&mut Status)) {
        self.touched.set(true);
        f(&mut self.status.lock().unwrap_or_else(|e| e.into_inner()));
    }

    fn run(mut self, rx: Receiver<Msg>) {
        let _hook = match Hook::start(self.tx.clone()) {
            Ok(h) => Some(h),
            Err(e) => {
                self.keyboard_on = false;
                self.edit(|s| s.hook_failed = true);
                self.log("ERROR", format!("Global keyboard listener unavailable: {e}"));
                None
            }
        };
        self.log("INFO", "Virtual Joystick started");
        self.step(Instant::now());

        loop {
            let msg = match self.next_deadline() {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(m) => Some(m),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => break,
                },
            };
            if let Some(m) = msg {
                if self.handle(m) {
                    break;
                }
            }
            self.step(Instant::now());
        }

        self.disconnect("Application closing");
        self.publish(Instant::now());
    }

    /// Brings everything up to date with the time and the last message.
    fn step(&mut self, now: Instant) {
        self.tick(now);
        self.plug_in_if_due(now);
        self.publish(now);
    }

    fn next_deadline(&self) -> Option<Instant> {
        let check = self.pad.is_some().then_some(self.check_at);
        self.auto.iter().flat_map(|r| [r.next, r.release]).chain([self.next_try, check]).flatten().min()
    }

    /// Returns true to shut down.
    fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Key { vk, down } => self.on_key(vk, down),
            Msg::Screen(s) => self.screen = s,
            Msg::SetConfig(cfg) => self.apply_config(*cfg),
            Msg::SetKeyboard(on) => self.set_keyboard(on),
            Msg::SetAutomation(on) => self.set_automation(on),
            Msg::SetPhone(on) => self.set_phone(on),
            Msg::Phone(link, report) => self.on_phone(link, report),
            Msg::Capture(on) => self.capture = on,
            Msg::Stop => self.stop(),
            Msg::Connect => self.connect(),
            Msg::Disconnect => self.disconnect("Disconnected"),
            Msg::Note { level, text } => self.log(level, text),
            Msg::Resync => self.resync_keys(),
            Msg::Shutdown => return true,
        }
        false
    }

    fn on_key(&mut self, vk: u32, down: bool) {
        if self.swallowed == Some(vk) {
            if !down {
                self.swallowed = None;
            }
            return;
        }
        let Some(slot) = self.pressed.get_mut(vk as usize) else { return };
        let was = std::mem::replace(slot, down);
        if !down || was {
            return; // releases and auto-repeat
        }
        if self.capture {
            self.capture = false;
            let stop = self.hotkeys[2] == Some(vk);
            self.edit(|s| s.captured = Some(if stop { keys::ESC } else { vk }));
            if !stop {
                self.pressed[vk as usize] = false;
                self.swallowed = Some(vk);
                return;
            }
        }
        match self.hotkeys.iter().position(|h| *h == Some(vk)) {
            Some(0) => self.set_keyboard(!self.keyboard_on),
            Some(1) => self.set_automation(!self.automation_on),
            Some(2) => self.stop(),
            _ => {}
        }
    }

    /// Releases keys that are no longer down. Key-ups are lost while the PC is
    /// locked or on a secure desktop, which would otherwise leave keys "held". It
    /// never presses a key: that would make `on_key` drop the real press (even
    /// Stop) as auto-repeat.
    fn resync_keys(&mut self) {
        // SAFETY: GetAsyncKeyState has no preconditions.
        let is_down = |vk: usize| unsafe { GetAsyncKeyState(vk as i32) } < 0;
        for (vk, slot) in self.pressed.iter_mut().enumerate() {
            *slot = *slot && is_down(vk);
        }
        self.swallowed = self.swallowed.filter(|vk| is_down(*vk as usize));
    }

    fn set_keyboard(&mut self, on: bool) {
        if self.keyboard_on != on {
            self.keyboard_on = on;
            self.log("INFO", if on { "Keyboard mapping on" } else { "Keyboard mapping off" });
        }
    }

    fn set_automation(&mut self, on: bool) {
        if self.automation_on != on {
            self.automation_on = on;
            self.log("INFO", if on { "Routines on" } else { "Routines off" });
            self.schedule_all(Instant::now());
        }
    }

    fn set_phone(&mut self, on: bool) {
        if self.link.is_some() == on {
            return;
        }
        self.phone = Screen::default();
        self.link = None;
        let mut error = None;
        if on {
            self.link_count += 1;
            let (tx, number) = (self.tx.clone(), self.link_count);
            match phone::Link::start(self.link_at, move |report| _ = tx.send(Msg::Phone(number, report))) {
                Ok(link) => self.link = Some(link),
                Err(e) => error = Some(e),
            }
        }
        match &error {
            Some(e) => self.log("ERROR", format!("The phone link did not open: {e}")),
            None => self.log("INFO", if on { "Phone link on" } else { "Phone link off" }),
        }
        let open = self.link.as_ref().map(|l| PhoneLink { port: l.port(), code: l.code().into(), playing: false });
        self.edit(|s| {
            s.phone = open;
            s.phone_error = error;
        });
    }

    fn on_phone(&mut self, link: u32, report: Report) {
        if self.link.is_none() || link != self.link_count {
            return;
        }
        self.phone = if let Report::Held(held) = report { held } else { Screen::default() };
        if matches!(report, Report::Held(_)) {
            return;
        }
        let playing = report == Report::Joined;
        self.edit(|s| {
            if let Some(phone) = &mut s.phone {
                phone.playing = playing;
            }
        });
        self.log("INFO", if playing { "A phone is connected" } else { "The phone is gone" });
    }

    fn stop(&mut self) {
        self.keyboard_on = false;
        self.automation_on = false;
        self.set_phone(false);
        self.screen = Screen::default();
        self.schedule_all(Instant::now());
        self.edit(|s| s.stopped = Some(Instant::now()));
        self.log("INFO", "Everything stopped: mapping, routines and phone link off, controller released");
    }

    fn tick(&mut self, now: Instant) {
        if !self.automation_on {
            return;
        }
        for (i, rt) in self.auto.iter_mut().enumerate() {
            let Some(action) = self.cfg.actions.get(i) else { continue };
            if rt.release.is_some_and(|at| now >= at) {
                rt.release = None;
                rt.next = Some(now + delay(action));
            }
            if rt.next.is_some_and(|at| now >= at) {
                rt.next = None;
                rt.release = Some(now + action.hold());
            }
        }
    }

    fn compute(&self) -> Output {
        let mut acc = Accum::default();
        acc.add_screen(&self.screen);
        acc.add_screen(&self.phone);
        if self.keyboard_on {
            for (vk, control) in &self.bindings {
                if self.pressed[*vk as usize] {
                    acc.press(*control);
                }
            }
        }
        if self.automation_on {
            for (rt, action) in self.auto.iter().zip(&self.cfg.actions) {
                if rt.release.is_some() {
                    acc.press(action.control);
                }
            }
        }
        acc.finish()
    }

    /// Plugs in a controller at once, unless there is one.
    fn connect(&mut self) {
        if self.pad.is_none() {
            self.next_try = Some(Instant::now());
            self.failed = 0;
        }
    }

    fn plug_in_if_due(&mut self, now: Instant) {
        if self.next_try.is_none_or(|at| now < at) {
            return;
        }
        self.next_try = None;
        let started = Instant::now();
        let error = match (self.plug)(self.cfg.ps4_pad) {
            Ok(pad) => return self.plugged_in(pad, now + started.elapsed()),
            Err(e) => e,
        };
        let missing = matches!(error, ConnectError::DriverMissing);
        let reason = match error {
            ConnectError::DriverMissing => "the ViGEmBus driver is not running".into(),
            ConnectError::Other(e) => e,
        };
        if self.failed == 0 {
            // Only the first of a row: hours of tries would push everything else out of the log.
            self.log("ERROR", format!("Could not plug in a controller: {reason}. Trying again until it works"));
        }
        // A driver that worked a moment ago is restarting, not missing.
        let never_there = missing && !self.had_pad;
        self.edit(|s| {
            s.driver_missing = never_there;
            s.connect_error = (!never_there).then_some(reason);
        });
        self.next_try = Some(now + self.backoff());
        self.failed += 1;
    }

    fn plugged_in(&mut self, pad: Box<dyn Controller>, now: Instant) {
        let index = pad.user_index();
        self.pad = Some(pad);
        self.had_pad = true;
        self.last_sent = Output::default();
        self.check_at = now + CHECK_EVERY;
        // A press that the loss cut short starts again, in full.
        for (rt, action) in self.auto.iter_mut().zip(&self.cfg.actions) {
            rt.release = rt.release.map(|_| now + action.hold());
        }
        self.edit(|s| {
            s.connected = true;
            s.driver_missing = false;
            s.connect_error = None;
            s.user_index = index;
        });
        let who = index.map_or(String::new(), |i| format!(" (player {})", i + 1));
        self.log("INFO", format!("Virtual {} controller connected{who}", self.cfg.pad_name()));
    }

    fn backoff(&self) -> Duration {
        RETRY_MAX.min(RETRY_MIN * 2u32.pow(self.failed.min(5))) // 2^5 s is already past the maximum
    }

    /// Unplugs the controller, and stops trying to plug one in.
    fn disconnect(&mut self, reason: &str) {
        self.next_try = None;
        self.edit(|s| s.connect_error = None);
        if let Some(mut pad) = self.pad.take() {
            let _ = pad.send(&Output::default()); // never leave anything held
            drop(pad); // unplugs the controller
            self.mark_disconnected();
            self.log("INFO", format!("Controller removed ({reason})"));
        }
    }

    fn mark_disconnected(&self) {
        self.edit(|s| {
            s.connected = false;
            s.user_index = None;
            s.output = Output::default();
        });
    }

    /// Sends a report that changed. An old one is sent again now and then, only to see whether
    /// the controller is still there.
    fn send(&mut self, out: Output, now: Instant) -> Result<(), String> {
        let Some(pad) = self.pad.as_mut() else { return Ok(()) };
        let check = now >= self.check_at;
        if check || out != self.last_sent {
            pad.send(&out)?;
            self.last_sent = out;
            self.check_at = now + CHECK_EVERY;
            if check {
                self.failed = 0;
            }
        }
        Ok(())
    }

    /// The first new controller is tried at once: after sleep or a driver restart that often works.
    fn lose_pad(&mut self, error: &str, now: Instant) {
        self.next_try = Some(now);
        if self.failed == 0 {
            self.log("ERROR", format!("Lost the controller: {error}"));
        } else {
            self.next_try = Some(now + self.backoff());
        }
        self.failed += 1;
        self.pad = None;
        self.mark_disconnected();
    }

    /// Pushes the new report to the pad (only when it changed) and the status to the UI.
    fn publish(&mut self, now: Instant) {
        let out = self.compute();
        if let Err(e) = self.send(out, now) {
            self.lose_pad(&e, now);
            self.plug_in_if_due(now);
            if let Err(e) = self.send(out, now) {
                self.lose_pad(&e, now);
            }
        }
        let state = Published {
            output: if self.pad.is_some() { out } else { Output::default() },
            keyboard_on: self.keyboard_on,
            automation_on: self.automation_on,
            retrying: self.next_try.is_some(),
        };
        // Skip the lock and the repaint for unrelated keystrokes in other apps.
        let touched = self.touched.get();
        if touched || self.published != Some(state) {
            self.published = Some(state);
            self.edit(|s| {
                s.output = state.output;
                s.keyboard_on = state.keyboard_on;
                s.automation_on = state.automation_on;
                s.retrying = state.retrying;
                s.next = self.auto.iter().map(|rt| rt.next).collect();
            });
            self.touched.set(false);
            self.ctx.request_repaint_after(if touched { Duration::ZERO } else { SHOW_WITHIN });
        }
    }
}

#[cfg(test)]
impl Engine {
    /// For UI tests: no thread, no keyboard hook, no driver.
    pub fn stub() -> Self {
        let (tx, _) = mpsc::channel();
        let (_, done) = mpsc::channel();
        Self { tx, status: Default::default(), handle: None, done }
    }

    /// Like `stub`, and hands back what the UI sends.
    pub fn stub_with_rx() -> (Self, Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        let mut engine = Self::stub();
        engine.tx = tx;
        (engine, rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_is_not_faster_than_straight() {
        let mut acc = Accum::default();
        acc.press(Control::LeftUp);
        acc.press(Control::LeftRight);
        let o = acc.finish();
        let mag = f32::from(o.lx).hypot(f32::from(o.ly));
        assert!(mag <= FULL + 1.0, "{mag}");
        assert!(o.lx > 0 && o.ly > 0);
    }

    #[test]
    fn opposite_keys_cancel() {
        let mut acc = Accum::default();
        acc.press(Control::LeftLeft);
        acc.press(Control::LeftRight);
        let o = acc.finish();
        assert_eq!((o.lx, o.ly), (0, 0));
    }

    #[test]
    fn buttons_and_triggers_merge() {
        let mut acc = Accum::default();
        acc.add_screen(&Screen { buttons: pad::BTN_A, lt: 100, ..Default::default() });
        acc.press(Control::Lt);
        acc.press(Control::B);
        let o = acc.finish();
        assert_eq!(o.buttons, pad::BTN_A | pad::BTN_B);
        assert_eq!(o.lt, 255);
    }

    fn core_with(cfg: Config) -> Core {
        Core::new(cfg, Arc::default(), eframe::egui::Context::default(), Box::new(|_| Err(ConnectError::DriverMissing)), mpsc::channel().0)
    }

    #[test]
    fn stop_closes_the_phone_link_and_lets_go_of_what_it_held() {
        let mut c = core_with(Config::default());
        c.link_at = Ipv4Addr::LOCALHOST.into();
        c.handle(Msg::SetPhone(true));
        let link = c.status.lock().unwrap().phone.clone().expect("the link is open");
        assert!(link.code.len() == 6 && !link.playing);
        let held = Report::Held(Screen { rx: 1.0, buttons: pad::BTN_A, ..Screen::default() });
        c.handle(Msg::Phone(c.link_count, Report::Joined));
        c.handle(Msg::Phone(c.link_count, held));
        assert!(c.status.lock().unwrap().phone.as_ref().unwrap().playing);
        assert_eq!((c.compute().rx, c.compute().buttons), (32767, pad::BTN_A));

        c.handle(Msg::Stop);
        assert_eq!(c.compute(), Output::default());
        assert!(c.link.is_none() && c.status.lock().unwrap().phone.is_none());
        // Something of the old link may still be in the queue, also after a new one opened.
        let old = c.link_count;
        c.handle(Msg::Phone(old, held));
        c.handle(Msg::SetPhone(true));
        c.handle(Msg::Phone(old, held));
        assert_eq!(c.compute(), Output::default());
    }

    #[test]
    fn a_phone_that_leaves_lets_go() {
        let mut c = core_with(Config::default());
        c.link_at = Ipv4Addr::LOCALHOST.into();
        c.handle(Msg::SetPhone(true));
        c.handle(Msg::Phone(1, Report::Held(Screen { ly: 1.0, ..Screen::default() })));
        assert_eq!(c.compute().ly, 32767);
        c.handle(Msg::Phone(1, Report::Left));
        assert_eq!(c.compute(), Output::default());
    }

    #[test]
    fn hotkey_is_edge_triggered() {
        // F9 = automation. Auto-repeat key-downs must not toggle again.
        let mut c = core_with(Config::default());
        assert!(!c.automation_on);
        c.on_key(0x78, true);
        assert!(c.automation_on);
        c.on_key(0x78, true);
        assert!(c.automation_on, "auto-repeat toggled it back");
        c.on_key(0x78, false);
        c.on_key(0x78, true);
        assert!(!c.automation_on);
    }

    #[test]
    fn capture_swallows_the_key_and_skips_hotkeys() {
        let mut c = core_with(Config::default());
        c.handle(Msg::Capture(true));
        c.on_key(0x78, true); // F9 while capturing
        assert!(!c.automation_on);
        assert_eq!(c.status.lock().unwrap().captured, Some(0x78));
        assert!(!c.capture);
    }

    #[test]
    fn editing_one_action_keeps_other_timers() {
        let mut cfg = Config {
            actions: vec![crate::config::AutoAction::default(); 2],
            ..Config::default()
        };
        let mut c = core_with(cfg.clone());
        c.set_automation(true);
        let (n0, n1) = (c.auto[0].next, c.auto[1].next);
        assert!(n0.is_some() && n1.is_some());
        cfg.actions[1].hold_ms = 500;
        c.apply_config(cfg);
        assert_eq!(c.auto[0].next, n0, "untouched action was rescheduled");
        assert_ne!(c.auto[1].next, n1, "edited action kept its old timer");
    }

    #[test]
    fn automation_presses_then_releases() {
        let cfg = Config {
            actions: vec![crate::config::AutoAction {
                control: Control::A,
                hold_ms: 200,
                min_secs: 1.0,
                max_secs: 1.0,
                random: false,
                enabled: true,
                id: 1,
            }],
            ..Config::default()
        };
        let mut c = core_with(cfg);
        c.set_automation(true);
        let t0 = Instant::now();
        c.tick(t0 + Duration::from_millis(500));
        assert_eq!(c.compute().buttons & pad::BTN_A, 0, "pressed too early");
        c.tick(t0 + Duration::from_millis(1100));
        assert_ne!(c.compute().buttons & pad::BTN_A, 0, "not pressed on time");
        c.tick(t0 + Duration::from_millis(1400));
        assert_eq!(c.compute().buttons & pad::BTN_A, 0, "never released");
        c.set_automation(false);
        assert_eq!(c.compute(), Output::default());
    }

    #[test]
    fn delay_respects_range() {
        let a = crate::config::AutoAction { min_secs: 1.0, max_secs: 2.0, ..Default::default() };
        for _ in 0..200 {
            let d = delay(&a).as_secs_f32();
            assert!((1.0..=2.0).contains(&d));
        }
        let fixed = crate::config::AutoAction { random: false, ..a };
        assert_eq!(delay(&fixed), Duration::from_secs(1));
    }

    #[test]
    fn captured_key_does_not_drive_the_pad() {
        let mut c = core_with(Config::default());
        c.handle(Msg::Capture(true));
        c.on_key(0x57, true); // W, bound to left stick up
        c.on_key(0x57, true); // auto-repeat
        assert_eq!(c.compute(), Output::default());
        c.on_key(0x57, false);
        c.on_key(0x57, true);
        assert_ne!(c.compute(), Output::default(), "W is dead after the capture");
    }

    #[test]
    fn stop_key_works_during_a_rebind_and_releases_everything() {
        let mut c = core_with(Config { actions: vec![crate::config::AutoAction::default()], ..Config::default() });
        c.set_automation(true);
        c.auto[0].release = Some(Instant::now());
        c.screen = Screen { lx: 1.0, buttons: pad::BTN_B, ..Default::default() };
        c.on_key(0x57, true);
        assert_ne!(c.compute(), Output::default());
        c.handle(Msg::Capture(true));
        c.on_key(0x79, true); // F10
        assert!(!c.automation_on && !c.keyboard_on && !c.capture);
        assert_eq!(c.compute(), Output::default());
        let status = c.status.lock().unwrap();
        assert_eq!(status.captured, Some(keys::ESC));
        assert!(status.stopped.is_some(), "the window cannot say that it stopped");
    }

    #[test]
    fn resync_never_presses_a_key() {
        let mut c = core_with(Config::default());
        c.resync_keys(); // whatever is physically held right now
        assert!(c.pressed.iter().all(|p| !p));
    }

    #[test]
    fn removing_an_action_keeps_other_timers() {
        let mut cfg = Config::default();
        (0..3).for_each(|_| cfg.add_action());
        let mut c = core_with(cfg.clone());
        c.set_automation(true);
        let (n1, n2) = (c.auto[1].next, c.auto[2].next);
        cfg.actions.remove(0);
        c.apply_config(cfg);
        assert_eq!((c.auto[0].next, c.auto[1].next), (n1, n2));
    }

    /// Stands in for the driver: refuses or loses controllers on demand.
    #[derive(Clone, Default)]
    struct FakeDriver(Arc<Mutex<Fake>>);

    #[derive(Default)]
    struct Fake {
        refuse: bool,
        missing: bool,
        /// Counts up to lose every controller plugged in so far.
        restarts: u32,
        tries: u32,
        /// Whether each controller plugged in so far was a PS4 one.
        types: Vec<bool>,
        sent: Vec<Output>,
    }

    struct FakeController {
        driver: FakeDriver,
        born: u32,
    }

    impl Controller for FakeController {
        fn user_index(&self) -> Option<u32> {
            None
        }

        fn send(&mut self, o: &Output) -> Result<(), String> {
            let mut d = self.driver.0.lock().unwrap();
            if d.restarts != self.born {
                return Err("not plugged in".into());
            }
            d.sent.push(*o);
            Ok(())
        }
    }

    impl FakeDriver {
        /// An engine on this driver, with its controller plugged in if the driver allows it.
        fn engine(&self, cfg: Config) -> Core {
            let driver = self.clone();
            let plug: Plug = Box::new(move |ps4| {
                let mut d = driver.0.lock().unwrap();
                d.tries += 1;
                match (d.missing, d.refuse) {
                    (true, _) => Err(ConnectError::DriverMissing),
                    (_, true) => Err(ConnectError::Other("busy".into())),
                    _ => {
                        d.types.push(ps4);
                        Ok(Box::new(FakeController { driver: driver.clone(), born: d.restarts }))
                    }
                }
            });
            let mut c = Core::new(cfg, Arc::default(), eframe::egui::Context::default(), plug, mpsc::channel().0);
            c.step(Instant::now());
            c
        }

        fn edit(&self, f: impl FnOnce(&mut Fake)) {
            f(&mut self.0.lock().unwrap());
        }

        /// Whether a turn to the right arrived.
        fn turned(&self) -> bool {
            self.0.lock().unwrap().sent.iter().any(|o| o.rx == 32767)
        }
    }

    /// Lets `secs` go by the way the engine thread does: from one deadline to the next.
    fn pass(c: &mut Core, from: Instant, secs: u64) -> Instant {
        let end = from + Duration::from_secs(secs);
        for _ in 0..10_000 {
            match c.next_deadline().filter(|at| *at <= end) {
                Some(at) => c.step(at.max(from)),
                None => {
                    c.step(end);
                    return end;
                }
            }
        }
        panic!("the engine never sleeps");
    }

    fn turn_every_4_minutes() -> Config {
        let turn = crate::config::AutoAction { control: Control::RightRight, hold_ms: 3770, min_secs: 240.0, max_secs: 240.0, random: false, enabled: true, id: 1 };
        Config { actions: vec![turn], ..Config::default() }
    }

    fn shown(c: &Core) -> Status {
        c.status.lock().unwrap().clone()
    }

    #[test]
    fn the_timer_goes_on_after_the_controller_was_lost() {
        let driver = FakeDriver::default();
        let mut c = driver.engine(turn_every_4_minutes());
        c.handle(Msg::SetAutomation(true));
        // The driver restarts and refuses new controllers for a while, across the first press.
        driver.edit(|d| (d.restarts, d.refuse) = (1, true));
        let now = pass(&mut c, Instant::now(), 300);
        assert!(!shown(&c).connected && shown(&c).automation_on);
        driver.edit(|d| d.refuse = false);
        let now = pass(&mut c, now, 30);
        assert!(shown(&c).connected, "gave up");
        driver.edit(|d| d.sent.clear());
        pass(&mut c, now, 240);
        assert!(driver.turned(), "no turn arrived");
    }

    #[test]
    fn automation_can_be_on_from_the_start() {
        let turns = |cfg: Config| {
            let driver = FakeDriver::default();
            let mut c = driver.engine(cfg);
            let now = pass(&mut c, Instant::now(), 230);
            assert!(!driver.turned(), "pressed before the wait was over");
            pass(&mut c, now, 20);
            (shown(&c).automation_on, driver.turned())
        };
        assert_eq!(turns(Config { automation_on_at_start: true, ..turn_every_4_minutes() }), (true, true));
        assert_eq!(turns(turn_every_4_minutes()), (false, false));
    }

    #[test]
    fn a_controller_the_user_unplugged_stays_away() {
        let driver = FakeDriver::default();
        let mut c = driver.engine(turn_every_4_minutes());
        c.handle(Msg::SetAutomation(true));
        c.handle(Msg::Disconnect);
        pass(&mut c, Instant::now(), 3600);
        assert_eq!((shown(&c).connected, driver.0.lock().unwrap().tries), (false, 1));
    }

    #[test]
    fn a_driver_installed_later_is_found_without_a_click() {
        let driver = FakeDriver::default();
        driver.edit(|d| d.missing = true);
        let mut c = driver.engine(Config::default());
        assert!(shown(&c).driver_missing);
        let now = pass(&mut c, Instant::now(), 600);
        driver.edit(|d| d.missing = false);
        pass(&mut c, now, 30);
        assert!(shown(&c).connected && !shown(&c).driver_missing);
    }

    #[test]
    fn hours_of_failed_tries_do_not_fill_the_log() {
        let driver = FakeDriver::default();
        driver.edit(|d| d.refuse = true);
        let mut c = driver.engine(Config::default());
        pass(&mut c, Instant::now(), 8 * 3600);
        assert!(driver.0.lock().unwrap().tries > 100, "stopped trying");
        assert_eq!(shown(&c).log.len(), 1, "{:?}", shown(&c).log);
    }

    #[test]
    fn changing_the_type_plugs_in_the_new_type() {
        let ps4 = || Msg::SetConfig(Box::new(Config { ps4_pad: true, ..Config::default() }));
        for waiting in [false, true] {
            let driver = FakeDriver::default();
            driver.edit(|d| d.refuse = waiting);
            let mut c = driver.engine(Config::default());
            c.handle(ps4());
            driver.edit(|d| d.refuse = false);
            pass(&mut c, Instant::now(), 5);
            assert!(shown(&c).connected);
            let types = driver.0.lock().unwrap().types.clone();
            assert_eq!(types, if waiting { vec![true] } else { vec![false, true] });
        }
    }

    #[test]
    fn an_idle_controller_that_disappears_is_noticed_and_replaced() {
        let driver = FakeDriver::default();
        let mut c = driver.engine(Config::default());
        driver.edit(|d| d.restarts = 1);
        pass(&mut c, Instant::now(), 6);
        assert_eq!((shown(&c).link(), driver.0.lock().unwrap().tries), (Link::Connected, 2));
    }

    #[test]
    fn a_restarting_driver_is_not_called_missing_and_can_be_given_up() {
        let driver = FakeDriver::default();
        let mut c = driver.engine(Config::default());
        driver.edit(|d| (d.restarts, d.missing) = (1, true));
        let now = pass(&mut c, Instant::now(), 60);
        assert_eq!(shown(&c).link(), Link::Connecting);
        c.handle(Msg::Disconnect);
        driver.edit(|d| d.missing = false);
        pass(&mut c, now, 600);
        assert_eq!((shown(&c).link(), shown(&c).connect_error), (Link::Unplugged, None));
    }

    #[test]
    fn a_press_that_a_loss_cut_short_starts_again_in_full() {
        let driver = FakeDriver::default();
        let mut c = driver.engine(turn_every_4_minutes());
        c.handle(Msg::SetAutomation(true));
        let at = c.auto[0].next.unwrap();
        c.step(at);
        // Lost one second into the press; found by the check, or by the release at the latest.
        driver.edit(|d| (d.restarts, d.sent) = (1, vec![]));
        c.check_at = at + Duration::from_secs(1);
        c.step(c.check_at);
        assert!(driver.turned(), "the new controller does not hold the stick");
        let release = c.auto[0].release.unwrap();
        assert!(release >= at + Duration::from_millis(1000 + 3770), "only {:?} of the press left", release - at);
    }

    #[test]
    fn a_controller_that_dies_at_once_every_time_is_not_plugged_in_without_end() {
        let driver = FakeDriver::default();
        let mut c = driver.engine(Config::default());
        let mut now = Instant::now();
        for _ in 0..600 {
            driver.edit(|d| d.restarts += 1);
            now = pass(&mut c, now, 1);
        }
        let tries = driver.0.lock().unwrap().tries;
        assert!((10..60).contains(&tries), "{tries} tries in ten minutes");
    }
}
