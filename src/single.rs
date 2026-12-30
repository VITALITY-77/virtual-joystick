//! One copy of the app per Windows session. A second one would plug in a second
//! controller, react to the same hotkeys and write the same settings file.

use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, HWND};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Held for as long as this copy is the only one. Windows lets go of it even after a crash.
/// Null when Windows could not make one: then nothing is held.
pub struct Claim(HANDLE);

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once; for a null one this does nothing.
        unsafe { CloseHandle(self.0) };
    }
}

/// None when another copy holds `name`.
fn claim(name: &str) -> Option<Claim> {
    let name = wide(name);
    // SAFETY: the name is NUL-terminated and outlives the call.
    let (handle, error) = unsafe { (CreateMutexW(null(), 0, name.as_ptr()), GetLastError()) };
    if handle.is_null() {
        // Denied: the other copy runs as administrator. Any other failure must not keep the app shut.
        return (error != ERROR_ACCESS_DENIED).then_some(Claim(null_mut()));
    }
    let claim = Claim(handle);
    (error != ERROR_ALREADY_EXISTS).then_some(claim)
}

/// The window of this app, of this or another copy. Null when there is none.
pub fn window(title: &str) -> HWND {
    // The title alone would also match an Explorer window of a folder with that name.
    let (class, title) = (wide("Window Class"), wide(title)); // the class of every winit window
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) }
}

/// Brings the window of the other copy to the front. False when it has none, or when Windows
/// does not let us open it: it is minimized and that copy runs as administrator.
fn show(title: &str) -> bool {
    let window = window(title);
    // SAFETY: a stale window handle is harmless.
    unsafe {
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
            if IsIconic(window) != 0 {
                return false;
            }
        }
        SetForegroundWindow(window);
    }
    true
}

pub enum Start {
    /// This is the only copy: keep the claim until the end.
    Only(Claim),
    /// Another copy is open, and its window is now in front.
    Shown,
    /// Another copy runs, but its window cannot be opened from here.
    Stuck,
}

/// Like `claim`, but gives a copy that is closing the time to finish: at most the 2 seconds
/// it waits for its engine, and a bit.
fn claim_soon(name: &str) -> Option<Claim> {
    const STEP: Duration = Duration::from_millis(50);
    (0..60).find_map(|_| {
        claim(name).or_else(|| {
            std::thread::sleep(STEP);
            None
        })
    })
}

/// `title` is the title of the app's window.
pub fn start(title: &str) -> Start {
    let name = format!("Local\\{title} is running");
    if let Some(claim) = claim(&name) {
        return Start::Only(claim);
    }
    for _ in 0..5 {
        let shown = show(title);
        // The window may belong to a copy that is just closing: then this one takes over.
        match claim_soon(&name) {
            Some(claim) => return Start::Only(claim),
            None if shown => return Start::Shown,
            None => {} // still starting, no window yet
        }
    }
    Start::Stuck
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_be_claimed_again_only_after_it_was_let_go() {
        let name = format!("Local\\vj-test-{}", std::process::id());
        let first = claim(&name);
        assert!(first.is_some());
        assert!(claim(&name).is_none());
        assert!(claim(&name).is_none(), "asking must not take it");
        drop(first);
        assert!(claim(&name).is_some());
    }

    #[test]
    fn a_copy_that_is_closing_makes_room() {
        let name = format!("Local\\vj-test-closing-{}", std::process::id());
        let (ready, open) = std::sync::mpsc::channel();
        let old = name.clone();
        let closing = std::thread::spawn(move || {
            let claim = claim(&old);
            ready.send(claim.is_some()).unwrap();
            std::thread::sleep(Duration::from_millis(300));
        });
        assert!(open.recv().unwrap() && claim(&name).is_none());
        assert!(claim_soon(&name).is_some());
        closing.join().unwrap();
    }
}
