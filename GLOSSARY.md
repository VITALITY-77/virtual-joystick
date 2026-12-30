# Virtual Joystick

A Windows app that plugs in a game controller that does not exist, and moves it for you.

## Language

**Controller**:
The virtual Xbox 360 or PS4 gamepad that Windows and games see.
_Avoid_: Pad (the code uses it for the part that talks to the **Driver**), joystick, device

**Driver**:
ViGEmBus, the separate program that lets Windows have a virtual **Controller**.
_Avoid_: Bus, backend

**Control**:
One thing on the **Controller** that can be pressed: a button, a trigger, or one direction of a stick.
_Avoid_: Input, button (for a stick direction)

**Binding**:
One keyboard key that presses one **Control**.
_Avoid_: Mapping (that is the whole mode), shortcut

**Keyboard mapping**:
The mode in which every **Binding** works.
_Avoid_: Keyboard mode

**Routine**:
One **Control** that is held for a set time, let go, and pressed again after a wait. The code and the settings file say `action`.
_Avoid_: Macro, script, timed action

**Routines**:
The mode in which every enabled **Routine** runs. The code and the settings file say `automation`.
_Avoid_: Bot, AFK mode, automation (in the app)

**Hotkey**:
A key that switches **Keyboard mapping** or **Routines**, or triggers **Stop**, from any window.
_Avoid_: Shortcut, binding

**Stop**:
Both modes off and every **Control** let go. The **Controller** stays plugged in. Settings files up to 1.1 say `panic_hotkey`.
_Avoid_: Panic, reset

**Lost**:
The **Controller** went away without the user asking. The app plugs in a new one.
_Avoid_: Disconnected (that is the user's own choice)
