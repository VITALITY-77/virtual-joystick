//! The virtual Xbox 360 or PS4 controller (ViGEmBus). The only module that touches the driver.
//!
//! The controller shows up in Windows as an ordinary, visible controller. It is
//! unplugged when this value is dropped.

use std::time::{Duration, Instant};

use vigem_client::{Client, DS4Report, DualShock4Wired, TargetId, XButtons, XGamepad, Xbox360Wired};

// XInput button bits.
pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const START: u16 = 0x0010;
pub const BACK: u16 = 0x0020;
pub const L3: u16 = 0x0040;
pub const R3: u16 = 0x0080;
pub const LB: u16 = 0x0100;
pub const RB: u16 = 0x0200;
pub const BTN_A: u16 = 0x1000;
pub const BTN_B: u16 = 0x2000;
pub const BTN_X: u16 = 0x4000;
pub const BTN_Y: u16 = 0x8000;

/// One full controller report. Stick Y is positive when pushed up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Output {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

pub enum ConnectError {
    /// The ViGEmBus driver is not installed (or not running).
    DriverMissing,
    Other(String),
}

/// A controller that is plugged in. Dropping it unplugs it.
pub trait Controller {
    /// Which Xbox player it is, from 0. PS4 controllers have no number.
    fn user_index(&self) -> Option<u32>;
    fn send(&mut self, o: &Output) -> Result<(), String>;
}

/// Plugs in a controller; true asks for a PS4 one. The engine is handed this, so its tests
/// can use a controller that fails on demand.
pub type Plug = Box<dyn FnMut(bool) -> Result<Box<dyn Controller>, ConnectError> + Send>;

/// The real thing: a controller made by the driver.
pub fn driver() -> Plug {
    Box::new(|ps4| Pad::connect(ps4).map(|pad| Box::new(pad) as Box<dyn Controller>))
}

enum Target {
    Xbox(Xbox360Wired<Client>),
    Ps4(DualShock4Wired<Client>),
}

struct Pad {
    target: Target,
    user_index: Option<u32>,
}

impl Pad {
    fn connect(ps4: bool) -> Result<Self, ConnectError> {
        let client = Client::connect().map_err(|e| match e {
            vigem_client::Error::BusNotFound => ConnectError::DriverMissing,
            other => ConnectError::Other(other.to_string()),
        })?;
        let other = |e: vigem_client::Error| ConnectError::Other(e.to_string());
        let mut pad = if ps4 {
            let mut target = DualShock4Wired::new(client, TargetId::DUALSHOCK4_WIRED);
            target.plugin().map_err(other)?;
            target.wait_ready().map_err(other)?;
            Self { target: Target::Ps4(target), user_index: None }
        } else {
            let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
            target.plugin().map_err(other)?;
            target.wait_ready().map_err(other)?;
            let user_index = target.get_user_index().ok();
            Self { target: Target::Xbox(target), user_index }
        };
        // The driver starts a new pad with its sticks about 10% off centre, and drops
        // an all-zero first report as "unchanged". So nudge one stick, then centre.
        for lx in [256, 0] {
            pad.send(&Output { lx, ..Output::default() }).map_err(ConnectError::Other)?;
        }
        Ok(pad)
    }
}

impl Controller for Pad {
    fn user_index(&self) -> Option<u32> {
        self.user_index
    }

    fn send(&mut self, o: &Output) -> Result<(), String> {
        retry_while_busy(|| match &mut self.target {
            Target::Xbox(target) => target.update(&XGamepad {
                buttons: XButtons(o.buttons),
                left_trigger: o.lt,
                right_trigger: o.rt,
                thumb_lx: o.lx,
                thumb_ly: o.ly,
                thumb_rx: o.rx,
                thumb_ry: o.ry,
            }),
            Target::Ps4(target) => target.update(&ps4_report(o)),
        })
        .map_err(|e| e.to_string())
    }
}

/// The driver refuses a report with ERROR_NO_MORE_ITEMS while Windows is not asking for
/// one, as in the first 10 to 40 ms after plugging in. That passes, so try again.
fn retry_while_busy(mut send: impl FnMut() -> Result<(), vigem_client::Error>) -> Result<(), vigem_client::Error> {
    const NO_MORE_ITEMS: vigem_client::Error = vigem_client::Error::WinError(259);
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match send() {
            Err(e) if e == NO_MORE_ITEMS && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            result => return result,
        }
    }
}

/// The same report as a PS4 controller sends it: 8-bit sticks with Y down, and the
/// D-pad as a direction number.
fn ps4_report(o: &Output) -> DS4Report {
    let axis = |v: i32| ((v + 32768) >> 8).min(255) as u8;
    let on = |bit: u16| o.buttons & bit != 0;
    let dir = |plus: u16, minus: u16| i8::from(on(plus)) - i8::from(on(minus));
    let mut buttons = match (dir(DPAD_RIGHT, DPAD_LEFT), dir(DPAD_UP, DPAD_DOWN)) {
        (0, 1) => 0,
        (1, 1) => 1,
        (1, 0) => 2,
        (1, -1) => 3,
        (0, -1) => 4,
        (-1, -1) => 5,
        (-1, 0) => 6,
        (-1, 1) => 7,
        _ => 8, // released
    };
    let pressed = [on(BTN_X), on(BTN_A), on(BTN_B), on(BTN_Y), on(LB), on(RB), o.lt > 0, o.rt > 0, on(BACK), on(START), on(L3), on(R3)];
    for (i, down) in pressed.into_iter().enumerate() {
        buttons |= u16::from(down) << (i + 4);
    }
    DS4Report {
        thumb_lx: axis(o.lx.into()),
        thumb_ly: axis(-i32::from(o.ly)),
        thumb_rx: axis(o.rx.into()),
        thumb_ry: axis(-i32::from(o.ry)),
        buttons,
        special: 0,
        trigger_l: o.lt,
        trigger_r: o.rt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_driver_is_tried_again_but_other_errors_are_not() {
        use vigem_client::Error;
        let run = |errors: Vec<Error>| {
            let (mut left, mut calls) = (errors.into_iter(), 0);
            let result = retry_while_busy(|| {
                calls += 1;
                left.next().map_or(Ok(()), Err)
            });
            (result, calls)
        };
        assert_eq!(run(vec![Error::WinError(259); 3]), (Ok(()), 4));
        assert_eq!(run(vec![Error::WinError(5)]), (Err(Error::WinError(5)), 1));
    }

    #[test]
    fn ps4_report_matches_the_xbox_one() {
        assert_eq!(ps4_report(&Output::default()), DS4Report::default());
        // Full up and right; A is cross, LB is L1, a pulled trigger also sets its button.
        let r = ps4_report(&Output { buttons: DPAD_UP | DPAD_RIGHT | BTN_A | LB, rt: 255, lx: 32767, ly: 32767, ry: -32768, ..Default::default() });
        assert_eq!((r.thumb_lx, r.thumb_ly, r.thumb_rx, r.thumb_ry), (255, 0, 128, 255));
        assert_eq!(r.buttons, 1 | 1 << 5 | 1 << 8 | 1 << 11);
        assert_eq!((r.trigger_l, r.trigger_r), (0, 255));
    }
}
