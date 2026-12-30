<div align="center">

<img src="docs/controller-3d.webp" width="720" alt="A blue and black game controller turning in 3D, its right stick going round">

# Virtual Joystick

**A game controller for Windows that you don't need to own.**
Your PC sees a real Xbox 360 or PS4 controller. You move it with your mouse, your keyboard, or a timer.

[**Download for Windows**](https://github.com/VITALITY-77/virtual-joystick/releases/latest) ·
[Install](#install) · [How it works](#how-it-works) · [Automatic timer](#set-an-automatic-timer) · [Settings](#settings) · [Help](#something-not-working)

</div>

![The Controller page: the controller in the middle, a label for every button around it](docs/controller.webp)

## What it can do

- **Play with the mouse.** Drag the sticks and hold the buttons on screen.
- **Play with the keyboard.** Give any controller button a key, in any game that supports controllers.
- **Press buttons on a timer.** For example: turn the right stick for 3 seconds, every 4 minutes.
- **Be an Xbox 360 or a PS4 controller.** Switch in Settings.
- **Keep working in the background.** Hotkeys, keys and timers go on while the app is minimized.
- **Stay connected.** If Windows loses the controller, the app brings it back by itself.
- **Stop at once.** `F10` lets go of everything.

It is free, open source, and one small exe. No account, no ads, and it never goes online.

## Install

1. **Get the driver (once).** Download and run the newest `ViGEmBus` setup from
   [its releases page](https://github.com/nefarius/ViGEmBus/releases/latest). Windows needs it to
   create a virtual controller. It asks for administrator rights.
   The driver is no longer updated, but this last version still works.
2. **Get the app.** Download `virtual-joystick.exe` from
   [Releases](https://github.com/VITALITY-77/virtual-joystick/releases/latest) and put it in a folder
   of its own, because it saves its settings next to itself.
3. **Open it.** A green **Connected** at the top means the controller is plugged in.

> [!NOTE]
> Windows may say **"Windows protected your PC"**, because the exe is not signed. Click **More info**,
> then **Run anyway**. If you would rather not, you can [build it yourself](#build).

To remove it, close the app and delete its folder. The driver is in Windows' list of installed apps.

## How it works

```mermaid
flowchart LR
    M[Mouse on the<br>on-screen controller] --> V
    K[Your keyboard] --> V
    T[Timer] --> V
    V[Virtual Joystick] --> D[ViGEmBus driver] --> G[Your game sees<br>a normal controller]
```

You can use all three at the same time. The controller on screen always shows what is being sent.

### Use your keyboard

![The Keyboard page: a list of keys and the controller button each one presses](docs/keyboard.webp)

1. Open **Keyboard**. The usual keys are already set, such as `W` `A` `S` `D` for the left stick.
2. Click a key to change it, then press the new one. `Esc` cancels.
3. Turn on **Keyboard mapping**, or press `F8` in the game.

You can also click a label on the **Controller** page, such as *LEFT TRIGGER*, and press a key.

## Set an automatic timer

![The controller page while a timer counts down to zero and then turns the right stick](docs/timer.webp)

![The Automation page with two timed actions and their countdowns](docs/automation.webp)

1. Open **Automation** and click **+ Add timed action**.
2. **Pick what to press**, for example *Right stick right* to turn the camera.
3. **Hold for**: how long to press it, up to 60 seconds.
4. **then wait**: how long until the next press, up to 24 hours. Turn on **random time** to wait
   a different time each round, between two limits.
5. Turn on **Automation**, or press `F9` in the game. The countdown shows when the next press comes.

Click a time to type it: `4 min`, `4:30`, `3.77 s` and `500 ms` all work. You can also drag it left or right.
Add as many actions as you like, up to 64; each has its own timer.

> [!TIP]
> **A full turn of the camera:** set *Right stick right*, **wait** `10 s` for now, and change **Hold for**
> until your character turns exactly once. Every game turns at its own speed. Then set the wait you want.

## Settings

![The Settings page: controller type, hotkeys, window options and the activity list](docs/settings.webp)

| Setting | What it does |
|---|---|
| **Controller type** | *Xbox 360* works in most games. Choose *PS4* if the game stops listening when you alt-tab, as FiveM does. |
| **Global hotkeys** | Click one and press the key you want instead. |
| **Keep this window on top** | The app stays visible over other windows. |
| **Keyboard mapping on at startup** | Your keys work as soon as the app opens. |
| **Automation on at startup** | Your timers start as soon as the app opens. `F9` then turns them **off**. |

| Hotkey | Action |
|---|---|
| `F8` | Keyboard mapping on or off |
| `F9` | Automation on or off |
| `F10` | Panic: both off, everything released |

Settings are saved by themselves in `virtual-joystick.toml`, next to the exe.

## Something not working?

| Problem | What to do |
|---|---|
| **Driver not installed** | Do step 1 of [Install](#install). The controller connects by itself within half a minute. |
| **Reconnecting** | Windows lost the controller, for example after sleep. The app keeps trying. If it stays like this, restart Windows. |
| **Not connected** | You pressed **Disconnect**. Press **Connect**. |
| **Opening the app again shows the same window** | That is on purpose: a second copy would plug in a second controller. |
| **The game stops listening when I alt-tab** | Choose **PS4** in Settings. Some games ignore every controller in the background; the app cannot change that. |
| **Keys and hotkeys do nothing in one game** | That game runs as administrator, and Windows hides its keys from other apps. Run Virtual Joystick as administrator too. The Panic button on screen always works. |
| **My settings are gone** | If the settings file is damaged, the app keeps it as `virtual-joystick.toml.bad` and starts with defaults. |

Still stuck? [Open an issue](https://github.com/VITALITY-77/virtual-joystick/issues).

## Fair play and privacy

- The controller is a normal, visible virtual device. The app does not hide itself or touch other programs.
  **Do not use it where a game or server forbids automation or virtual controllers.**
- To react to your keys, the app sees every key press. It only checks them against your keys and hotkeys.
  Nothing you type is saved or sent anywhere.

## Build

```
cargo build --release
```

Needs [Rust](https://rustup.rs) stable plus either the MSVC C++ build tools (preferred for release
builds) or a MinGW toolchain with the `x86_64-pc-windows-gnu` target.
Output: `target\release\virtual-joystick.exe`. Tests: `cargo test`.

`powershell -ExecutionPolicy Bypass -File install.ps1` then installs it for your
user with Desktop and Start menu shortcuts.

## Code layout

- `main.rs` window setup.
- `ui.rs`, `padview.rs` the interface, theme and on-screen pad.
- `glass.rs` the backdrop and glass panels. Own code; the look is inspired by [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass).
- `assets/` the controller picture and the script that renders it (`python render_pad.py`, needs numpy and Pillow); `make_icon.py` draws the logo and `make_spin.py` the turning controller above from it.
- `engine.rs` one thread that owns the pad: merges on-screen, keyboard and
  automation input, sleeps on a channel until something happens.
- `hook.rs` system-wide keyboard listener (low-level hook, event driven).
- `pad.rs` the only code that talks to the driver.
- `config.rs`, `keys.rs` settings (TOML) and key names.
- `single.rs` makes sure only one copy is open.

The words used in the code and the app are explained in [GLOSSARY.md](GLOSSARY.md).

Not affiliated with Sony, Microsoft, Rockstar Games or Cfx.re.

## License

[MIT](LICENSE).
