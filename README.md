<div align="center">

<img src="docs/controller-3d.webp" width="720" alt="A glossy black and blue game controller with a silver V, turning in 3D">

# Virtual Joystick

**A game controller for Windows that you don't need to own.**
Your PC sees a normal Xbox 360 or PS4 controller. You move it with your mouse, your keyboard, your phone, or a timer.

[**Download for Windows**](https://github.com/VITALITY-77/virtual-joystick/releases/latest) ·
[Install](#install) · [How it works](#how-it-works) · [Phone](#use-your-phone-as-the-controller) · [Routines](#routines-press-buttons-on-a-timer) · [Alt-tab](#does-it-work-while-i-am-alt-tabbed) · [Settings](#settings) · [Help](#something-not-working) · [3D model](#the-3d-controller)

</div>

![The Controller page: the controller in the middle, a label for every button around it](docs/controller.webp)

## What it can do

- **Play with the mouse.** Drag the sticks and hold the buttons on screen.
- **Play with the keyboard.** Give any controller button a key, in any game that supports controllers.
- **Play with your phone.** Touch sticks, all buttons and gyro, in the browser of the phone. Nothing to install on it.
- **Press buttons on a timer.** A *routine* holds a button, waits, and does it again. For example: turn the right stick for 3 seconds, every 4 minutes.
- **Be an Xbox 360 or a PS4 controller.** Switch in Settings.
- **Keep working in the background.** Hotkeys, keys and routines go on while the app is minimized or behind the game.
- **Stay connected.** If Windows loses the controller, the app brings it back by itself.
- **Stop at once.** `F10` or the red button lets go of everything, and the app shows that it did.

It is free, open source, and one small exe. No account, no ads, and nothing goes through the internet.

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
    P[Your phone] --> V
    T[Routines] --> V
    V[Virtual Joystick] --> D[ViGEmBus driver] --> G[Your game sees<br>a normal controller]
```

You can use all of them at the same time. The controller on screen always shows what is being sent.

### Use your keyboard

![The Keyboard page: a list of keys and the controller button each one presses](docs/keyboard.webp)

1. Open **Keyboard**. The usual keys are already set, such as `W` `A` `S` `D` for the left stick.
2. Click a key to change it, then press the new one. `Esc` cancels.
3. Turn on **Keyboard mapping**, or press `F8` in the game.

You can also click a label on the **Controller** page, such as *Left trigger*, and press a key.

## Use your phone as the controller

<img src="docs/phone-page.webp" width="720" alt="The page on the phone: two touch sticks, the direction keys, the four symbol keys, L1 to R3, Select, Start and a gyro button">

1. Put the phone and the PC on **the same Wi-Fi**. No Wi-Fi? Switch on the hotspot of the phone and connect the PC to it.
2. In the app open **Phone** and switch on **Phone link**.
   The first time, Windows asks if the app may use the network. Choose **Allow**.
3. Point the camera of the phone at the code on the screen and open the link.
4. Hold the phone sideways and tap **Start**.

![The Phone page of the app: a switch, a QR code, the address and the code](docs/phone.webp)

**Gyro:** tap *Gyro* on the phone.

| Choice | What it does |
|---|---|
| **Aim** | Turn and tilt the phone, and the right stick follows. If you like, only while L2 is held. |
| **Steer** | Tilt the phone like a steering wheel, and the left stick goes left and right. |

> [!NOTE]
> Browsers give motion data only to encrypted pages. Your PC makes the certificate for that itself, so the phone
> shows a **warning page** the first time. It is your own PC: tap **Advanced** (or **Show details**), then **Continue**.
> Never do that on a page you do not know. The sticks and buttons work without this step.

Good to know:

- The link is off until you switch it on, and it closes when you press `F10` or close the app.
- A phone needs the six-digit code, which is new each time. One phone plays at a time.
- If the phone goes away or its screen turns off, everything it held is let go of.
- Use it on a Wi-Fi you trust. Without the encrypted page, others on the same Wi-Fi could read along.
- It was tested with the touch and motion simulation of a desktop browser, **not yet with a real Android phone or iPhone**.
  Does something not work on yours? [Tell me](https://github.com/VITALITY-77/virtual-joystick/issues).

## Routines: press buttons on a timer

![A routine counts down to zero and then turns the right stick](docs/timer.webp)

![The Routines page with two routines and their countdowns](docs/routines.webp)

1. Open **Routines** and click **+ Add routine**.
2. **Pick what to press**, for example *Right stick right* to turn the camera.
3. **Hold for**: how long to press it, up to 60 seconds.
4. **then wait**: how long until the next press, up to 24 hours. Turn on **Random time** to wait
   a different time each round, between two limits.
5. Switch **Routines** on, or press `F9` in the game. The ring and the countdown show when the next press comes.

Click a time to type it: `4 min`, `4:30`, `3.77 s` and `500 ms` all work. You can also drag it left or right.
Add as many routines as you like, up to 64; each has its own timer.

> [!TIP]
> **A full turn of the camera:** set *Right stick right*, **wait** `10 s` for now, and change **Hold for**
> until your character turns exactly once. Every game turns at its own speed. Then set the wait you want.

## Does it work while I am alt-tabbed?

**Virtual Joystick does, always.** It keeps sending while it is minimized or while you use another window.
**The game must also keep listening**, and that is up to the game.

| Game | Works alt-tabbed? |
|---|---|
| **FiveM** (GTA V) | Yes, but not out of the box: set **Settings > Controller type > PS4** once. Last tested in the game on 30 December 2026 with version 1.3: a routine turned the camera with the game in front and with another window in front. |
| Other games | It depends on the game. Do the test below, it takes a minute. |

Why PS4? In FiveM an Xbox controller goes silent as soon as the game is not the window in front.
A PS4 controller is read in another way, and that way keeps working.

**Test any game:**

1. In the game's video settings choose *borderless* or *windowed*, so that you can still see it after you alt-tab.
2. In Virtual Joystick choose the **PS4** controller type. Restart the game if it does not notice the change.
3. Alt-tab to Virtual Joystick and drag the right stick with the mouse.
4. Does the camera in the game turn? Then keys and routines work too while you are alt-tabbed.
5. Nothing moves? Try the **Xbox 360** type. If that does nothing either, the game ignores every controller
   in the background, and no setting in this app can change that.

A game may still log you out for being away, and servers have their own rules about it. Check them first.

## Settings

![The Settings page: controller type, hotkeys, window options and the activity list](docs/settings.webp)

| Setting | What it does |
|---|---|
| **Controller type** | *Xbox 360* works in most games. Choose *PS4* if the game stops listening when you alt-tab, as FiveM does. |
| **Global hotkeys** | Click one and press the key you want instead. |
| **Keep this window on top** | The app stays visible over other windows. |
| **Keyboard mapping on at startup** | Your keys work as soon as the app opens. |
| **Routines on at startup** | Your routines start as soon as the app opens. `F9` then turns them **off**. |

| Hotkey | Action |
|---|---|
| `F8` | Keyboard mapping on or off |
| `F9` | Routines on or off |
| `F10` | Stop: both off, the phone link closed, everything released |

Settings are saved by themselves in `virtual-joystick.toml`, next to the exe. Files from older versions keep working.

The moving background follows Windows: switch off **Settings > Accessibility > Visual effects > Animation effects**
and it stands still. It also stands still whenever another window is in front, so your game does not lose speed to it.

## Something not working?

| Problem | What to do |
|---|---|
| **Driver not installed** | Do step 1 of [Install](#install). The controller connects by itself within half a minute. |
| **Connecting** (and it stays) | Windows lost the controller, for example after sleep. The app keeps trying. If it stays like this, restart Windows. |
| **Not connected** | You pressed **Disconnect**. Press **Connect**. |
| **Opening the app again shows the same window** | That is on purpose: a second copy would plug in a second controller. |
| **The game stops listening when I alt-tab** | Choose **PS4** in Settings. More in [Does it work while I am alt-tabbed?](#does-it-work-while-i-am-alt-tabbed) |
| **F8, F9 or F10 do nothing** | On many laptops these keys change the sound or the light. Hold `Fn` as well, or pick other keys in Settings. Up to version 1.1 they also failed while the app's own window was in front; 1.2 fixes that. |
| **Keys and hotkeys do nothing in one game** | That game runs as administrator, and Windows hides its keys from other apps. Run Virtual Joystick as administrator too. The Stop button on screen always works. |
| **The phone cannot open the page** | Both must be on the same Wi-Fi, and guest networks often keep devices apart. Did Windows ask about the network and you chose *Cancel*? Press **Open the firewall settings** on the Phone page and tick Virtual Joystick, *Private* and *Public*. |
| **Gyro does nothing** | Open the encrypted page (see [the note above](#use-your-phone-as-the-controller)) and allow motion data if the phone asks. |
| **My settings are gone** | If the settings file is damaged, the app keeps it as `virtual-joystick.toml.bad` and starts with defaults. |

Still stuck? [Open an issue](https://github.com/VITALITY-77/virtual-joystick/issues).

## Fair play and privacy

- The controller is a normal, visible virtual device. The app does not hide itself or touch other programs.
  **Do not use it where a game or server forbids automation or virtual controllers.**
- To react to your keys, the app sees every key press. It only checks them against your keys and hotkeys.
  Nothing you type is saved or sent anywhere.
- The phone link works inside your own network only. The app opens a port for it while the link is on, and closes it after.

## Build

```
cargo build --release
```

Needs [Rust](https://rustup.rs) stable plus either the MSVC C++ build tools (preferred for release
builds) or a MinGW toolchain, with its C compiler, and the `x86_64-pc-windows-gnu` target.
Output: `target\release\virtual-joystick.exe`. Tests: `cargo test`.

`powershell -ExecutionPolicy Bypass -File install.ps1` then installs it for your
user with Desktop and Start menu shortcuts.

## Code layout

- `main.rs` window setup.
- `ui.rs`, `padview.rs` the interface, theme and on-screen pad.
- `backdrop.rs` the moving backdrop, drawn by the graphics chip.
- `glass.rs` the glass panels and the light around a mode that is on.
- `assets/` the 3D controller, its pictures and the scripts that make them (see below).
- `engine.rs` one thread that owns the pad: merges the input of the screen, the phone, the keyboard and the
  routines, and sleeps on a channel until something happens. The code and the settings file call routines `automation` and `actions`.
- `phone.rs`, `assets/phone.html` the phone link: a small web server and the page that it shows.
- `hook.rs` system-wide keyboard listener (low-level hook, event driven).
- `pad.rs` the only code that talks to the driver.
- `config.rs`, `keys.rs` settings (TOML) and key names.
- `single.rs` makes sure only one copy is open.

The words used in the code and the app are explained in [GLOSSARY.md](GLOSSARY.md).

## The 3D controller

[`assets/controller.glb`](assets/controller.glb) is the controller you see in the app: 66 parts, 2 MB, ready for
Blender, three.js or any other program that opens glTF files.

It is **"PS5 Controller" by [Taohid Animation](https://sketchfab.com/taohidanimation)**
([Sketchfab](https://sketchfab.com/3d-models/ps5-controller-b7bb9c5102a04cb0b1966c6d02bad7d6)), licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), in the copy split into parts from
[Kollynce/dualsense-controller](https://github.com/Kollynce/dualsense-controller).
**Changed here:** a new glossy black-to-blue paint, new materials and key symbols, and a silver V with wings, for VITALITY, in place of the logo.

| Script | What it makes |
|---|---|
| `paint_model.py` | `controller.glb` from the original model |
| `render_model.py` | the pictures in the app and the turning controller at the top of this page |
| `make_icon.py` | the app icon |

The pictures are rendered with [Mitsuba 3](https://www.mitsuba-renderer.org) and cleaned with
[Intel Open Image Denoise](https://www.openimagedenoise.org).

## Thanks

All code here is written for this app. These are where ideas for the look came from:

- [Liquid Glass UI](https://github.com/bilalgursen/liquid-glass) and Apple's Liquid Glass: the glass panels.
- [Libraries.dev](https://github.com/Jakubantalik/Libraries.dev) by Jakub Antalik: the light that runs around a mode that is on, and the tab that stretches like a drop.
- [Evil Charts](https://github.com/legions-developer/evilcharts): the countdown ring.
- [60fps.design](https://60fps.design): slow, flowing motion. The window runs at 60 pictures a second while it is in front.

Not affiliated with Sony, Microsoft, Rockstar Games or Cfx.re.

## License

The code is [MIT](LICENSE). The 3D model and the pictures made from it (`assets/controller.glb`, `pad.png`, `knob.png`,
`icon.png`, `icon.ico` and the pictures in `docs/`) are under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/): keep the credit above when you use them.
