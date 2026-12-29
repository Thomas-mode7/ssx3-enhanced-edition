# Controller vibration

Coded in `crates/ssx3/src/mods/rumble.rs` (`rumble.enabled`, on by default as it is the original
behaviour). Unit tests only so far: not felt on a real controller yet.

## In the game
- `Player_PulseRumble` (0x1278d0) raises the level, `Player_UpdateRumble` (0x1278e8) follows the vibration
  option of the game's own menu and stays silent in replays.
- `PS2Pad_Update` (0x326eb0) sends changed motors through `scePadSetActDirect(port, slot, data)`
  (0x400190): byte 0 switches the small motor, byte 1 is the large one (0, or 50 to 255). The mod reads
  them there.

## To the controller
- gilrs drives Xbox-type controllers on Windows and everything on Linux. On Windows it only drives what
  the system calls a `Gamepad`; PS4 and PS5 controllers are not, so gilrs reads them without vibration.
- Those get their HID output report directly (`hidapi`, Windows only, in Rust without C code). Layout from
  Linux's [`hid-playstation.c`](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c).
  A thread of its own finds and writes to the controller, repeats every second and stops the motors if
  the window goes silent.
- **USB only.** Over Bluetooth, vibration needs the controller's enhanced reports, and those break the
  ordinary Windows input until it is switched off
  ([SDL's documentation](https://wiki.libsdl.org/SDL3/SDL_HINT_JOYSTICK_ENHANCED_REPORTS)). Supporting it
  means reading the buttons ourselves too.
- Motors stop when the game is paused by a menu of ours, hidden or closed.

## Checking
F2, "Vibrations" page: the test button runs both motors for 0.6 s without the game. The console says
`[rumble] controller 09cc opened`, or why not. If the button works but a race does not vibrate, look at the
game's side: its vibration option, then `scePadInfoAct` (0x3ffd60).
