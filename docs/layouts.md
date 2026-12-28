# Controller layouts and hotkeys

The intent holds the controls of each emulated system, and the hotkeys, in `emukeep.toml`. `emukeep
apply` writes them into each emulator's own files for the pads connected now.

```toml
players = ["playstation", "steam"]   # optional: who is player 1, 2, ...

[layout.gamecube]
nintendo = "positions"               # or "labels"
keep_keyboard = false                # true keeps keyboard and mouse bindings
z = "r1"                             # one control, by SDL3 positional element
[layout.gamecube.family.steam]
z = "l1"                             # a family of pads: playstation, xbox, nintendo, steam, or 054c:09cc
[layout.gamecube.game.GALE01]
a = "east"                           # a game, by the emulator's native id

[layout.switch]
motion = "dsu"                       # "pad", "dsu" or "off"; also per family and per game

[hotkeys]
quit = ["back", "start"]
```

## Systems and controls

`[layout.<system>]` is accepted for `gamecube`, `wii` (Remote, Nunchuk and Classic Controller),
`wiiu`, `switch`, `3ds`, `ps1`, `ps2` and `retropad` (RetroArch). An unknown system, control,
element or family, or a game id the emulator would not take, is refused when the intent loads, and
the message lists the valid ones. A layout also needs an emulator in the intent that renders its
system, a file under `emulators/` (an empty one will do): Dolphin for `gamecube` and `wii`, Cemu for
`wiiu`, Eden or Ryubing for `switch`, Azahar for `3ds`, DuckStation for `ps1`, PCSX2 for `ps2`
and RetroArch for `retropad`. Otherwise nothing would write it, and it is refused when the intent
loads, naming the emulators that would. A target with no layout renderer, such as PPSSPP (generic) or RPCS3, renders none.
Elements are SDL3's positional names: `south`, `east`, `west`,
`north`, `dpad_up` ..., `l1`, `r1`, `l2`, `r2`, `l3`, `r3`, `back`, `start`, `guide`, `misc1`,
`paddle1` ... `paddle4`, `touchpad`, `left_stick`, `right_stick` and a direction of either stick.

Every system ships a default layout. An entry in `[layout.<system>]` changes one control; a family
override beats it and a game override beats the family's. Where a maker's family
(`playstation`) and a model's (`054c:09cc`) both match the pad, the model's wins. `nintendo = "positions"` (default) makes
the emulated A the button on the right whatever is printed on the pad; `"labels"` makes it the
button SDL labels A on the player's pad.

## The controls of each system

| System | Controls |
|---|---|
| `gamecube` | `a`, `b`, `x`, `y`, `z`, `start`, `l`, `r`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `main_stick`, `c_stick`, `main_stick_modifier` |
| `wii` | `a`, `b`, `one`, `two`, `minus`, `plus`, `home`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `shake`, `pointer`, `pointer_recenter`, `nunchuk_c`, `nunchuk_z`, `nunchuk_stick`, `nunchuk_shake`, `classic_a`, `classic_b`, `classic_x`, `classic_y`, `classic_zl`, `classic_zr`, `classic_l`, `classic_r`, `classic_minus`, `classic_plus`, `classic_home`, `classic_dpad_up`, `classic_dpad_down`, `classic_dpad_left`, `classic_dpad_right`, `classic_left_stick`, `classic_right_stick` |
| `wiiu` | `a`, `b`, `x`, `y`, `l`, `r`, `zl`, `zr`, `plus`, `minus`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `left_stick_click`, `right_stick_click`, `left_stick`, `right_stick` |
| `switch` | `a`, `b`, `x`, `y`, `l`, `r`, `zl`, `zr`, `plus`, `minus`, `home`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `left_stick_click`, `right_stick_click`, `left_stick`, `right_stick` |
| `3ds` | `a`, `b`, `x`, `y`, `l`, `r`, `zl`, `zr`, `start`, `select`, `home`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `circle_pad`, `c_stick` |
| `ps1` | `cross`, `circle`, `square`, `triangle`, `l1`, `r1`, `l2`, `r2`, `l3`, `r3`, `select`, `start`, `analog`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `left_stick`, `right_stick` |
| `ps2` | `cross`, `circle`, `square`, `triangle`, `l1`, `r1`, `l2`, `r2`, `l3`, `r3`, `select`, `start`, `analog`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `left_stick`, `right_stick` |
| `retropad` | `a`, `b`, `x`, `y`, `l`, `r`, `l2`, `r2`, `l3`, `r3`, `select`, `start`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`, `left_stick`, `right_stick` |

## Motion

`motion` picks where the emulated pad's gyro and accelerometer read from, resolved like a control:
the system's default, then the layout, then the family, then the game.

- `pad`: the connected pad's own sensors, through SDL.
- `dsu`: a CemuHook (DSU) server at 127.0.0.1:26760, slot 0: on a Deck, EmuDeck's `GyroDSU`, which
  serves the built-in gyro.
- `off`: no motion. Cemu, Ryubing and Azahar turn it off; Eden and Dolphin have their motion keys
  removed, so they read their own default, which no pad drives.

Wii U and Switch layouts default to `pad`. Wii and 3DS layouts write no motion unless they name a
source, so the emulator keeps what it has. `motion` is refused when the intent loads on any
other system, and for a source an emulator of the system cannot read: Dolphin takes `pad` and
`off`, not `dsu`, as it names a DSU device after what the server reports. With `pad` and a pad
SDL reads no sensor on, that player's motion is left as it is with a warning naming the
emulator, and the rest of the layout is written.

## Hotkeys

`quit`, `menu`, `save_state`, `load_state`, `next_slot`, `previous_slot` and `fast_forward`, each
a list of elements pressed together. Hotkeys are written only when the intent has a `[hotkeys]`
table, as layouts are only for a system with a `[layout.<system>]` table; an empty `[hotkeys]`
writes the defaults. The defaults are EmuDeck's: Share+Options, Share+R3,
Share+R1, Share+L1, Options+R1, Options+L1 and Share+R2. An action is written where the emulator
has a controller hotkey for it and left out where it has none. Quit for Cemu and Azahar is left to
`launch`. Any other hotkey is a native entry on the emulator's own key.

## Players

Up to four. Under Steam they follow Steam Input's slots; otherwise external pads come before
built-in ones. `players = [...]` in the intent forces the order, and `EMUKEEP_PLAYER1=<family>`
makes that family player 1, taking its place in `players`. A family with no connected pad is
skipped with a warning, and an `EMUKEEP_PLAYER1` that names no family is left out with one.

## What apply does

- Keyboard and mouse bindings of the players written are removed unless `keep_keyboard = true`.
- A per-game layout is a named profile `emukeep-<system>-<id>` that the game's own file selects.
  Azahar has no per-game input, so it warns and the system's layout applies. RetroArch writes a
  game's layout into the game's existing override file of each core.
- Eden's joystick numbers come from the pad's SDL mapping, and a pad SDL has no mapping for is
  refused. Ryubing's face buttons use SDL's labels. Cemu writes player 1 as the GamePad (`controller0.xml`) and players 2 to 4 as Wii U Pro
  Controllers (`controller1.xml` to `controller3.xml`), each file whole, so every setting in them
  is the layout's and a native entry on one is refused.
- The Switch controller is a Pro Controller when docked, and Handheld only when undocked with the
  Deck's built-in pad as player 1. The docked flag is the display profile named by
  `apply --profile <name>`, else `default`.
- With EmuDeck's AutoMap on for an emulator (Dolphin, Cemu, Ryubing) its layouts are refused with
  a reason pointing at the toggle, unless an intent entry turns it off in the same run. When
  EmuDeck's settings cannot be read, the layout is written with a warning that AutoMap may undo it.
- With no pad listed, or SDL3 unavailable, PCSX2, DuckStation and RetroArch layouts are still
  written by position; Cemu, Eden, Azahar, Ryubing and Dolphin skip theirs with a warning and the
  rest of the target is written. `emukeep doctor` reports this need under `apply / prune`.
- A file a layout wrote is read back after saving; if it does not read back as staged, every file of the target is put back.
- A second `apply` with the same pads changes nothing.
