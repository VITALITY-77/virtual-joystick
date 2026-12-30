//! Virtual Joystick: a virtual Xbox 360 or PS4 controller with an on-screen pad,
//! system-wide keyboard bindings and timed routines.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("virtual-joystick targets Windows 10/11 only");

mod backdrop;
mod config;
mod engine;
mod glass;
mod hook;
mod keys;
mod pad;
mod padview;
mod phone;
mod single;
mod ui;

use eframe::egui;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, SystemParametersInfoW, MB_ICONERROR, SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA};

/// Position and inner size of the window: centred in the part of the screen that the
/// taskbar leaves free, and small enough to fit there.
fn place(work: egui::Rect) -> (egui::Pos2, egui::Vec2) {
    let borders = egui::vec2(16.0, 40.0);
    let size = egui::vec2(1180.0, 680.0).min(work.size() - borders).max(MIN_SIZE);
    let free = (work.size() - borders - size).max(egui::Vec2::ZERO);
    (work.min + free / 2.0, size)
}

const MIN_SIZE: egui::Vec2 = egui::vec2(960.0, 560.0);

fn work_area() -> egui::Rect {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: SPI_GETWORKAREA writes one RECT. Before the window library makes the process
    // DPI aware, Windows gives it in unscaled units, which is what the window size uses.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0) } != 0;
    let (left, top, right, bottom) = if ok { (r.left, r.top, r.right, r.bottom) } else { (0, 0, 1366, 728) };
    egui::Rect::from_min_max(egui::pos2(left as f32, top as f32), egui::pos2(right as f32, bottom as f32))
}

const TITLE: &str = "Virtual Joystick";

/// Windows' "Animation effects" setting. On, if Windows does not say.
fn animations_on() -> bool {
    let mut on = 1;
    // SAFETY: this action writes one BOOL to the pointer.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast::<windows_sys::Win32::Foundation::BOOL>().cast(), 0) };
    on != 0
}

/// Sleeps until Windows puts the next picture on the screen. The graphics driver could wait for
/// that too, but some keep a processor core busy all the while. False when Windows cannot say.
fn next_picture() -> bool {
    // SAFETY: it has no preconditions.
    unsafe { DwmFlush() >= 0 }
}

/// Gives the title bar the colour of the backdrop's top edge.
fn dark_title_bar() {
    let window = single::window(TITLE);
    // Dark is all that Windows 10 can do; it refuses the colour (blue, green, red).
    for (what, value) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1u32), (DWMWA_CAPTION_COLOR, 0x001A_0803)] {
        // SAFETY: both settings read four bytes; a missing window only makes the call fail.
        unsafe { DwmSetWindowAttribute(window, what as u32, (&raw const value).cast(), 4) };
    }
}

/// The release build has no console, so a startup failure needs a window.
fn error_box(text: &str) {
    let (text, title) = (single::wide(text), single::wide(TITLE));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
}

fn main() -> eframe::Result {
    let _claim = match single::start(TITLE) {
        single::Start::Only(claim) => claim,
        single::Start::Shown => return Ok(()),
        single::Start::Stuck => {
            error_box("Virtual Joystick is already running, but its window cannot be opened from here.\nClick it in the taskbar. If it is not there, end it in Task Manager and open it again.");
            return Ok(());
        }
    };
    let path = config::default_path();
    let loaded = config::load(&path);

    let (position, size) = place(work_area());
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("icon.png is valid"))
            .with_position(position)
            .with_inner_size(size)
            .with_min_inner_size(MIN_SIZE),
        ..Default::default()
    };
    options.glow_options.vsync = false; // see next_picture
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, loaded, path)))),
    );
    if let Err(e) = &result {
        error_box(&format!("Virtual Joystick could not start:\n{e}"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_above_the_taskbar() {
        for (w, h) in [(1366.0, 720.0), (1280.0, 680.0), (1920.0, 1032.0)] {
            let work = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
            let (at, size) = place(work);
            assert!(work.contains(at) && work.contains(at + size + egui::vec2(16.0, 40.0)), "{w}x{h}: {at:?} {size:?}");
        }
    }
}
