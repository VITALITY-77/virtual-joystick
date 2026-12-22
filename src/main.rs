//! Virtual Joystick: a virtual Xbox 360 or PS4 controller with an on-screen pad,
//! system-wide keyboard bindings and timed actions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("virtual-joystick targets Windows 10/11 only");

mod config;
mod engine;
mod glass;
mod hook;
mod keys;
mod pad;
mod padview;
mod ui;

use eframe::egui;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};

fn main() -> eframe::Result {
    let path = config::default_path();
    let loaded = config::load(&path);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Virtual Joystick")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("icon.png is valid"))
            .with_inner_size([1180.0, 680.0])
            .with_min_inner_size([960.0, 560.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Virtual Joystick",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, loaded, path)))),
    );
    if let Err(e) = &result {
        // The release build has no console, so a startup failure needs a window.
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(&format!("Virtual Joystick could not start:\n{e}")), wide("Virtual Joystick"));
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
    }
    result
}
