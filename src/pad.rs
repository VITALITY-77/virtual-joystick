//! The virtual Xbox 360 or PS4 controller (ViGEmBus). The only module that touches the driver.
//!
//! The controller shows up in Windows as an ordinary, visible controller. It is
//! unplugged when this value is dropped.

use std::io;
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::ptr::null;
use std::time::{Duration, Instant};

use vigem_client::{Client, DS4Report, TargetId, XButtons, XGamepad};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_IO_PENDING, ERROR_NO_MORE_ITEMS};
use windows_sys::Win32::System::Threading::CreateEventW;
use windows_sys::Win32::System::IO::{DeviceIoControl, GetOverlappedResult, OVERLAPPED};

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
/// All of the above; the others mean nothing.
pub const ALL_BUTTONS: u16 = 0xf3ff;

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
    /// An error means that the controller is gone, also when `o` is what was sent before.
    fn send(&mut self, o: &Output) -> Result<(), String>;
}

/// Plugs in a controller; true asks for a PS4 one. The engine is handed this, so its tests
/// can use a controller that fails on demand.
pub type Plug = Box<dyn FnMut(bool) -> Result<Box<dyn Controller>, ConnectError> + Send>;

/// Controllers made by the ViGEmBus driver.
pub fn driver() -> Plug {
    Box::new(|ps4| Pad::connect(ps4).map(|pad| Box::new(pad) as Box<dyn Controller>))
}

// What the driver can be asked to do.
const PLUG_IN: u32 = 0x2A_A004;
const UNPLUG: u32 = 0x2A_A008;
const WAIT_READY: u32 = 0x2A_A010;
const XBOX_REPORT: u32 = 0x2A_A808;
const PS4_REPORT: u32 = 0x2A_A80C;
const XBOX_USER_INDEX: u32 = 0x2A_E81C;

/// Every request starts with its size and the number of the controller it is about.
#[repr(C)]
struct Request<T> {
    size: u32,
    serial: u32,
    body: T,
}

/// The body of `PLUG_IN`.
#[repr(C)]
struct Kind {
    target_type: i32,
    vendor: u16,
    product: u16,
}

/// Asks the driver for something and returns the body, which only `XBOX_USER_INDEX` fills in.
/// vigem-client has the same calls, but it waits for ever when Windows rejects a request at
/// once, as it can when the driver is gone. Its engine would then freeze.
fn request<T>(driver: RawHandle, code: u32, serial: u32, body: T) -> io::Result<T> {
    let size = size_of::<Request<T>>() as u32;
    let mut request = Request { size, serial, body };
    let data = (&raw mut request).cast();
    let answer = if code == XBOX_USER_INDEX { size } else { 0 };
    // SAFETY: `request`, `transfer` and the event outlive the call: it is over, or was never
    // accepted, when this block ends. Bodies are plain #[repr(C)] data as the driver expects.
    unsafe {
        let mut transfer: OVERLAPPED = std::mem::zeroed();
        transfer.hEvent = CreateEventW(null(), 1, 0, null());
        if transfer.hEvent.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut count = 0;
        let done = DeviceIoControl(driver, code, data, size, data, answer, &mut count, &mut transfer) != 0
            || GetLastError() == ERROR_IO_PENDING && GetOverlappedResult(driver, &transfer, &mut count, 1) != 0;
        let result = if done { Ok(()) } else { Err(io::Error::last_os_error()) };
        CloseHandle(transfer.hEvent);
        result?;
    }
    Ok(request.body)
}

struct Pad {
    driver: Client,
    ps4: bool,
    serial: u32,
    user_index: Option<u32>,
}

impl Pad {
    fn connect(ps4: bool) -> Result<Self, ConnectError> {
        let driver = Client::connect().map_err(|e| match e {
            vigem_client::Error::BusNotFound => ConnectError::DriverMissing,
            other => ConnectError::Other(other.to_string()),
        })?;
        let (target_type, id) = if ps4 { (2, TargetId::DUALSHOCK4_WIRED) } else { (0, TargetId::XBOX360_WIRED) };
        // The driver has no way to ask for a free number: the first one it takes is free.
        let plug_in = |serial| request(driver.as_raw_handle(), PLUG_IN, serial, Kind { target_type, vendor: id.vendor, product: id.product });
        let mut serial = 1;
        while let Err(e) = plug_in(serial) {
            serial += 1;
            if serial > 64 {
                return Err(ConnectError::Other(e.to_string()));
            }
        }
        // From here on, dropping `pad` unplugs it.
        let mut pad = Self { driver, ps4, serial, user_index: None };
        pad.request(WAIT_READY, ()).map_err(|e| ConnectError::Other(e.to_string()))?;
        if !ps4 {
            pad.user_index = pad.request(XBOX_USER_INDEX, 0).ok();
        }
        // The driver starts a new pad with its sticks about 10% off centre, and drops
        // an all-zero first report as "unchanged". So nudge one stick, then centre.
        for lx in [256, 0] {
            pad.send(&Output { lx, ..Output::default() }).map_err(ConnectError::Other)?;
        }
        Ok(pad)
    }

    fn request<T>(&self, code: u32, body: T) -> io::Result<T> {
        request(self.driver.as_raw_handle(), code, self.serial, body)
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        let _ = self.request(UNPLUG, ()); // closing the driver, right after this, would do it too
    }
}

impl Controller for Pad {
    fn user_index(&self) -> Option<u32> {
        self.user_index
    }

    fn send(&mut self, o: &Output) -> Result<(), String> {
        retry_while_busy(|| if self.ps4 { self.request(PS4_REPORT, ps4_report(o)).map(drop) } else { self.request(XBOX_REPORT, xbox_report(o)).map(drop) })
            .map_err(|e| e.to_string())
    }
}

/// The driver refuses a report with ERROR_NO_MORE_ITEMS while Windows is not asking for
/// one, as in the first 10 to 40 ms after plugging in. That passes, so try again.
fn retry_while_busy(mut send: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match send() {
            Err(e) if e.raw_os_error() == Some(ERROR_NO_MORE_ITEMS as i32) && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            result => return result,
        }
    }
}

fn xbox_report(o: &Output) -> XGamepad {
    XGamepad {
        buttons: XButtons(o.buttons),
        left_trigger: o.lt,
        right_trigger: o.rt,
        thumb_lx: o.lx,
        thumb_ly: o.ly,
        thumb_rx: o.rx,
        thumb_ry: o.ry,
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
        let run = |errors: Vec<i32>| {
            let (mut left, mut calls) = (errors.into_iter(), 0);
            let result = retry_while_busy(|| {
                calls += 1;
                left.next().map_or(Ok(()), |code| Err(io::Error::from_raw_os_error(code)))
            });
            (result.map_err(|e| e.raw_os_error()), calls)
        };
        assert_eq!(run(vec![259; 3]), (Ok(()), 4));
        assert_eq!(run(vec![5]), (Err(Some(5)), 1));
    }

    #[test]
    fn a_request_that_windows_rejects_at_once_fails_instead_of_waiting_for_ever() {
        use std::os::windows::fs::OpenOptionsExt;
        const OVERLAPPED_IO: u32 = 0x4000_0000;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // NUL is a device too, and knows none of these requests.
            let nul = std::fs::OpenOptions::new().read(true).write(true).custom_flags(OVERLAPPED_IO).open(r"\\.\NUL").unwrap();
            let _ = tx.send(request(nul.as_raw_handle(), PS4_REPORT, 1, ps4_report(&Output::default())).map(drop).is_err());
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true));
    }

    #[test]
    fn requests_have_the_sizes_the_driver_checks() {
        let sizes = [size_of::<Request<()>>(), size_of::<Request<Kind>>(), size_of::<Request<XGamepad>>(), size_of::<Request<DS4Report>>(), size_of::<Request<u32>>()];
        assert_eq!(sizes, [8, 16, 20, 20, 12]);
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

    /// Needs ViGEmBus, and plugs real virtual controllers in: `cargo test real_driver -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_driver_makes_both_types_and_says_when_one_is_gone() {
        for ps4 in [false, true] {
            let mut pad = Pad::connect(ps4).unwrap_or_else(|_| panic!("no controller, PS4: {ps4}"));
            assert_eq!(pad.user_index().is_some(), !ps4);
            let right = Output { rx: 32767, ..Output::default() };
            for wait in [0, 0, 0, 500, 1000] {
                std::thread::sleep(Duration::from_millis(wait));
                let started = Instant::now();
                pad.send(&right).expect("the same report again");
                assert!(started.elapsed() < Duration::from_millis(50), "{:?}", started.elapsed());
            }
            pad.request(UNPLUG, ()).unwrap();
            std::thread::sleep(Duration::from_millis(800));
            assert!(pad.send(&right).is_err(), "nobody notices that the controller is gone");
        }
    }
}
