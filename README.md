# Virtual Joystick

<img src="assets/icon.png" width="160" alt="Virtual Joystick logo: a blue game controller">

A virtual Xbox 360 or PS4 controller for Windows with a small GUI. It creates a real
(visible) controller through the ViGEmBus driver, so games and apps see an
ordinary gamepad, and it keeps working while you alt-tab because the
controller is a system device and its inputs come from a system-wide keyboard
listener and global hotkeys, not from the window you are looking at.

Rust, egui/eframe, `vigem-client`. One portable exe.

## One-time requirement: ViGEmBus

Windows cannot create a virtual gamepad without a kernel driver. Install
**ViGEmBus** once (needs administrator rights) from
<https://github.com/nefarius/ViGEmBus/releases>. Its author has retired the
project, but the last release still installs and works. Without it the app
runs and shows a red "Driver not installed" banner with a link.

## Using it

- **Controller** page: drag the sticks, hold the buttons. The pad also mirrors
  what the keyboard and automation are sending. Click any label (for example
  LEFT TRIGGER), then press a key to bind it.
- **Keyboard** page: all bindings in a list. Most keys work; Esc cancels and
  cannot be bound. Mapping works in every window except administrator ones (see
  below). Diagonals are normalised, opposite stick directions cancel.
- **Automation** page: timed actions. Pick a control, how long to hold it, and
  an interval (fixed, or random between min and max).
- **Settings** page: global hotkeys, controller type (Xbox 360 or PS4), keep the
  window on top, activity log.

| Default hotkey | Action |
|---|---|
| `F8` | Keyboard mapping on/off |
| `F9` | Automation on/off |
| `F10` | Panic: both off, controller released |

Turning a source off releases whatever it held. Panic releases everything, even
while the app waits for a new key, and leaves the controller plugged in.
Disconnect and closing the app send a neutral report and unplug it.

Settings are saved next to the exe in `virtual-joystick.toml`. A file that cannot
be read is kept as `virtual-joystick.toml.bad`.

## Limits worth knowing

- Windows does not deliver keystrokes to this app while an administrator
  (elevated) window has focus, so keyboard bindings and hotkeys, including the
  Panic key, stop working there. The on-screen Panic button still works. Run
  Virtual Joystick as administrator to match an elevated game or tool.

- Many games ignore or pause controller input while their window is not in the
  foreground. The virtual pad itself always works; whether a given game reads it
  in the background is up to that game. FiveM reads Xbox controllers through
  Windows.Gaming.Input, which is silent for a window without focus. PS4
  controllers do not go through it, so try that type there (Settings page).
- The controller is a normal, visible virtual device and the app does nothing
  to hide itself or touch other programs. Do not use it where a game or service
  forbids controller automation or virtual input devices.

## Build

```
cargo build --release
```

Needs Rust stable plus either the MSVC C++ build tools (preferred for release
builds) or a MinGW toolchain with the `x86_64-pc-windows-gnu` target.
Output: `target\release\virtual-joystick.exe`. Tests: `cargo test`.

`powershell -ExecutionPolicy Bypass -File install.ps1` then installs it for your
user with Desktop and Start menu shortcuts.

## Layout

- `main.rs` window setup.
- `ui.rs`, `padview.rs` the interface, theme and on-screen pad.
- `glass.rs` the backdrop and glass panels. Own code; the look is inspired by [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass).
- `assets/` the controller picture and the script that renders it (`python render_pad.py`, needs numpy and Pillow); `make_icon.py` draws the logo from it.
- `engine.rs` one thread that owns the pad: merges on-screen, keyboard and
  automation input, sleeps on a channel until something happens.
- `hook.rs` system-wide keyboard listener (low-level hook, event driven).
- `pad.rs` the only code that talks to the driver.
- `config.rs`, `keys.rs` settings (TOML) and key names.

Not affiliated with Sony, Microsoft, Rockstar Games or Cfx.re.
