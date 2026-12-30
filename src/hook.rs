//! System-wide keyboard listener (low-level hook). Event driven: the thread
//! sleeps in `GetMessageW` between keys and a twice-a-second watchdog, and it
//! sees keys no matter which window has focus. Keys are observed, never blocked.

use crate::engine::Msg;
use std::ptr::null_mut;
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Input::{RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_REMOVE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer,
    SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_USER,
};

static SINK: OnceLock<Sender<Msg>> = OnceLock::new();
const WATCHDOG_MS: u32 = 500;

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // HC_ACTION == 0: the only code that carries a real keyboard event.
    if code == 0 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let vk = unsafe { (*(lparam as *const KBDLLHOOKSTRUCT)).vkCode };
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let up = matches!(wparam as u32, WM_KEYUP | WM_SYSKEYUP);
        if down || up {
            if let Some(sink) = SINK.get() {
                let _ = sink.send(Msg::Key { vk, down });
            }
        }
    }
    // SAFETY: forwards the untouched arguments down the hook chain.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Gives back the raw keyboard input that the window library (winit) asks for but this app does
/// not use. As long as a program has it, Windows hides most of the keys pressed in that program's
/// own window from every low-level hook: with this app in front, 19 of 20 presses of a hotkey,
/// even Stop, were lost. Call it once the window exists.
pub fn drop_raw_input() {
    // Usage page 1, usage 6: keyboards.
    let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_REMOVE, hwndTarget: null_mut() };
    // SAFETY: one valid entry, with its size. If it fails, nothing changes.
    unsafe { RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32) };
}

pub struct Hook {
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl Hook {
    pub fn start(sink: Sender<Msg>) -> Result<Self, String> {
        let _ = SINK.set(sink);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let handle = thread::Builder::new()
            .name("keyboard-hook".into())
            .spawn(move || {
                // SAFETY: plain Win32 calls on this thread's own message queue.
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    PeekMessageW(&mut msg, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
                    let thread_id = GetCurrentThreadId();
                    // The thread sleeps almost always, but when a key arrives its callback must
                    // run at once: a starved hook thread gets the hook silently removed.
                    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                    let module = GetModuleHandleW(std::ptr::null());
                    let mut hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0);
                    if hook.is_null() {
                        let _ = ready_tx.send(Err("Windows refused the keyboard hook".into()));
                        return;
                    }
                    let _ = ready_tx.send(Ok(thread_id));
                    // Watchdog: Windows silently removes a low-level hook whose callback was
                    // ever too slow (busy machine), with no notification. Reinstalling every
                    // WATCHDOG_MS bounds the outage, and the engine re-reads the real
                    // key state so a key-up lost in the gap cannot leave anything held.
                    let timer = SetTimer(null_mut(), 0, WATCHDOG_MS, None);
                    loop {
                        let r = GetMessageW(&mut msg, null_mut(), 0, 0);
                        if r == 0 || r == -1 {
                            break;
                        }
                        if msg.message == WM_TIMER {
                            let fresh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0);
                            if !fresh.is_null() {
                                UnhookWindowsHookEx(hook);
                                hook = fresh;
                            }
                            if let Some(sink) = SINK.get() {
                                let _ = sink.send(Msg::Resync);
                            }
                        }
                    }
                    if timer != 0 {
                        KillTimer(null_mut(), timer);
                    }
                    UnhookWindowsHookEx(hook);
                }
            })
            .map_err(|e| format!("cannot start keyboard thread: {e}"))?;
        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self { thread_id, handle: Some(handle) }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => Err("keyboard thread exited unexpectedly".into()),
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: posting to a thread id we own; harmless if it already exited.
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
