# SDL3, pads and the kernel's input devices

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on
2027-01-01, when comments were removed. These facts were not checked again against upstream. Unless
a line says observed, it is what the code relies on, and the comments did not say how it was found.

See also [the GUID order research](15-ryujinx-guid-order.md) and
[the binding schemas](19-binding-schemas.md) for the GUID layout.

## SDL3 numbers and types

Used in `controllers/sdl3/ffi.rs`.

| What | Value |
|---|---|
| `SDL_INIT_JOYSTICK`, `SDL_INIT_GAMEPAD` | `0x200`, `0x2000`. No video subsystem, so no display is needed. |
| `SDL_HINT_NORMAL` | 1. An environment variable of the same name wins over the hint. Emulators set their hints this way. |
| `SDL_HINT_OVERRIDE` | 2 |
| `SDL_GAMEPAD_BUTTON_SOUTH`, `EAST`, `WEST`, `NORTH` | 0, 1, 2, 3 |
| `SDL_GamepadButtonLabel` | 1 to 4 are A, B, X, Y. 5 to 8 are cross, circle, square, triangle, which emukeep counts as A, B, X, Y. A Nintendo pad's A is its east button. |
| `SDL_GamepadType` | 1 standard, 2 Xbox 360, 3 Xbox One, 4 PS3, 5 PS4, 6 PS5, 7 Switch Pro, 8 left Joy-Con, 9 right Joy-Con, 10 Joy-Con pair, 11 GameCube, 12 Steam |
| `SDL_SensorType` | 1 accel, 2 gyro, 3 and 4 the left Joy-Con's, 5 and 6 the right one's |
| `bool`, `SDL_JoystickID`, `SDL_GUID` | C `bool`, `Uint32`, 16 bytes returned by value |
| `SDL_HARDWARE_BUS_VIRTUAL` | `0xff`, the bus in a virtual joystick's GUID (`BUS_VIRTUAL` in `controllers/guid`) |

## What SDL3 reports of a pad

- `SDL_GetJoystickSerial` answers only for an opened joystick. A DS4 or DualSense over HIDAPI
  reports its MAC. Most pads report nothing.
- `SDL_GetJoystickPlayerIndexForID` returns -1 for none. Under Steam the index is the Steam Input
  slot.
- `SDL_GetGamepadMappingForID` returns null for a joystick that is no gamepad. The string is
  allocated by SDL and freed with `SDL_free`.
- A left and a right Joy-Con that SDL combines are one device, `057e:2008`. Apart they are
  `057e:2006` and `057e:2007`. SDL does not say which left goes with which right.
- SDL lists the Steam Deck's built-in pad (`28de:1205`) first. Steam Input's virtual pad is
  `28de:11ff`.
- Steam says a run is under it with the `SteamVirtualGamepadInfo` variable
  (`controllers/layouts/order.rs`, `under_steam`).
- SDL3 does not expose its table of pad types by vendor and product. So the type of a stored id
  cannot be known (`controllers/family`).
- A third-party pad can be typed as a maker's: a HORIPAD mini4 (`0f0d:00ee`) as PS4, a PDP pad
  (`0e6f:02a4`) as Xbox One.
- The Cemu and Azahar fixtures hold `03008fe54c050000cc09000000006800` for a DualShock 4. The tests call it
  the pad over Bluetooth as SDL2 reports it. That was not checked: [research 15](15-ryujinx-guid-order.md)
  gives bus 3 for USB and 5 for Bluetooth.

## The kernel's input devices

Used in `controllers/devices` and `launch/evdev.rs`.

- `/sys/class/input/input<N>` holds `id/bustype`, `id/vendor`, `id/product`, `id/version`, `uniq`
  (the serial), `name` and `capabilities/key`. A joystick has a `js<N>` entry in it (joydev).
- `capabilities/key` is a bitmap printed as hex words of 64 bits, the most significant first.
- Key codes: `BTN_LEFT` `0x110`, `BTN_JOYSTICK` `0x120`, `BTN_SOUTH` (`BTN_GAMEPAD`) `0x130`,
  `BTN_SELECT` `0x13a` (Share, Create, Back), `BTN_START` `0x13b` (Options, Menu).
- An `input_event` read from `/dev/input/event<N>` is 24 bytes on a 64-bit machine: 16 bytes of
  time, then the type (u16), the code (u16) and the value (i32). `EV_KEY` is 1. Value 2 is a key
  repeating while held.
- A read of an event node blocks until the device does something.
