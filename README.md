# Virtual Joystick

<img src="assets/icon.png" width="160" alt="Virtual Joystick logo: a blue game controller">

A free virtual game controller for Windows. Your PC sees a real Xbox 360 or PS4
controller, and you drive it with your mouse, your keyboard, or a timer. It keeps
working while you are in another window.

![The Controller page](assets/screenshot.png)

## Install

1. Install the free **ViGEmBus** driver once, from
   <https://github.com/nefarius/ViGEmBus/releases> (it asks for administrator
   rights). Windows cannot create a virtual controller without a driver. The
   project is retired, but its last release still works.
2. Download `virtual-joystick.exe` from this project's **Releases** page and put
   it in a folder of its own. It keeps its settings next to itself.
3. Open it. A green **Connected** means your controller is plugged in.

Windows may warn about an unknown publisher, because the exe is not signed. You can
also build it yourself, see [Build](#build).

## Using it

- **Controller** page: drag the sticks, hold the buttons. The pad also mirrors
  what the keyboard and automation are sending. Click any label (for example
  LEFT TRIGGER), then press a key to bind it.
- **Keyboard** page: all bindings in a list. Most keys work; Esc cancels and
  cannot be bound. Mapping works in every window except administrator ones (see
  below). Diagonals are normalised, opposite stick directions cancel.
- **Automation** page: timed actions. Pick a control, how long to hold it, and how
  long to wait before the next time (fixed or random). Times can be typed as
  `4 min`, `4:30`, `3.77 s` or `500 ms`, and a countdown shows the next press.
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
  in the background is up to that game. If a game stops listening when you
  alt-tab, choose the PS4 type on the Settings page: FiveM ignores an Xbox
  controller without focus but was tested to accept a PS4 one.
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

## Code layout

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

## License

[MIT](LICENSE).
