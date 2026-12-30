# Virtual Joystick

A Windows app that plugs in a game controller that does not exist, and moves it for you.

## Language

**Controller**:
The virtual Xbox 360 or PS4 gamepad that Windows and games see.
_Avoid_: Pad, joystick, device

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

**Timed action**:
One **Control** that is held for a set time, let go, and pressed again after a wait.
_Avoid_: Macro, script, timer entry

**Automation**:
The mode in which every enabled **Timed action** runs.
_Avoid_: Bot, AFK mode

**Hotkey**:
A key that switches **Keyboard mapping** or **Automation**, or triggers **Panic**, from any window.
_Avoid_: Shortcut, binding

**Panic**:
Both modes off and every **Control** let go. The **Controller** stays plugged in.
_Avoid_: Stop, reset

**Lost**:
The **Controller** went away without the user asking. The app plugs in a new one.
_Avoid_: Disconnected (that is the user's own choice)
