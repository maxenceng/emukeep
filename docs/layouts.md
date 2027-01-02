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
the emulated A the button on the right whatever is printed on the pad (the GameCube and the Wii Remote have defaults of their own, made for a pad with a right stick and shoulder buttons, with A on `south`); `"labels"` makes it the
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

Wii U and Switch layouts default to `pad`, as their games aim and steer with the gyro. Wii and 3DS layouts write no motion unless they name a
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
- Eden does not open a game's profile when the game starts: it reads the buttons from the game's
  own file, `custom/<id>.ini`. So `apply` writes each connected player's buttons there too, as well
  as in the profile, which keeps the layout selectable in Eden. A native entry of yours on one of
  those keys stays yours, and a player you switched off by hand in Eden's window for that game is
  switched on again when their pad is there, unless you set `player_N_connected = false` for the
  game. The controller type and vibration set in that window are the layout's again too. [Taking the layout out of the intent](#a-games-layout-you-take-out) undoes
  it.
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
- A global native entry on a key the layout writes is refused, except on a
  [plug key](#a-line-of-your-own-wins). A [game's own entry](#a-games-own-entry-wins) is not refused.
- A player whose pad is gone is [unplugged](#a-player-whose-pad-is-gone).
- A file a layout wrote is read back after saving; if it does not read back as staged, every file of the target is put back.
- A second `apply` with the same pads changes nothing.

## A player whose pad is gone

A layout can give a system up to four players. A player with no pad connected is an *absent
player*. `apply`, and `launch` through it, unplug that player, so games do not wait for a missing
controller. The next `apply` with the pad back plugs the player in again with its layout.

This happens only for a system that has a `[layout.<system>]` table. A game with a layout of its
own gets the same in its own files.

Only a player set to a pad is unplugged. A player set to a keyboard, a mouse or another device
is left byte for byte as it was. So is a mixed player, who reads one of those beside a pad.

No player is unplugged when no pad is connected, or when the pads could not be listed.

| Emulator | How a player is unplugged | What stays |
|---|---|---|
| Dolphin, GameCube | `Dolphin.ini [Core] SIDevice<n>` goes from 6 (standard controller) to 0 | a GameCube adapter, a GBA, bongos or any other device in the port |
| Dolphin, Wii | `Source` of `[WiimoteN]` goes from 1 (emulated) to 0 | a real Wii Remote |
| Eden | `player_N_connected=false`; in a game's own file the key is removed, which Eden reads as unplugged | a player with A, B or any button or stick you set to another device; a key Eden itself puts on another button does not count |
| Cemu | `controllerN.xml` is written with no controller type and no controller | a profile with a keyboard or another device in it; a missing file stays missing |
| Ryubing | the player's item leaves `input_config` | a keyboard item; a player Ryubing swaps devices for by itself |
| PCSX2, DuckStation | `Type = None` in `[PadN]` | a pad section with any binding that is not SDL's |
| RetroArch, Azahar | nothing to do | RetroArch gives every player a controller by its own default; Azahar has one player |

Dolphin also plugs in every player a layout writes, up to four. It fills only an empty port or
remote.

Ryubing's item holds the player's own settings, such as its deadzones. They are not kept: the
player gets a new item when the pad is back.

### A line of your own wins

A *plug key* says whether a game sees a controller for a player: Dolphin's `SIDevice<n>` and
`Source`, and the `Type` of a PCSX2 or DuckStation pad. A native entry may set one beside a layout. Then
`apply` writes your value, and the layout neither plugs that player in nor unplugs them. It still
writes the player's buttons.

```toml
# emulators/dolphin.toml: port 2 is a GameCube adapter, whatever pads are connected
["Dolphin.ini".Core]
SIDevice1 = 12
```

This also means that `SIDevice1 = 6` keeps player 2 plugged in when the pad is gone, and games may
wait for it. `emukeep pads` can then fail on the missing pad, as for any player who is plugged in.
In PCSX2 and DuckStation the value is used in the input profile of a game with a layout of its own too. In
Eden, a game's own `player_N_connected` in the intent wins in that game.

`apply --dry-run` names each player it would unplug, and `apply` each one it did. With `--json`
this is a change of kind `unplugged`, with `player`, `system` and `game`.

`emukeep pads` marks an unplugged player `unplugged` where the emulator keeps the old pad's
bindings, and does not count that pad as a failure. Cemu's emptied profile and Ryubing's removed
item hold no pad, so there is nothing to list there.

In Eden a player whose A or B has no input of a pad is left too, such as one whose layout puts A on
an element the pad does not have. 
A player `apply` cannot judge, such as one with a key twice in the file, is left as it is with a
warning, and the rest of the layout is written.

## A game's layout you take out

This is for Eden only. A game's file keeps the buttons of its layout, so the game would not go back
to your general controls by itself. The next `apply`, and `launch` through it, removes them.

- It looks at every `custom/<id>.ini` whose game has no `[layout.switch.game.<id>]` in the intent,
  with or without pads, and with no `[layout.switch]` at all.
- A player is emukeep's when `player_N_profile_name` holds the exact name emukeep gives that game
  and player (`emukeep-switch-<id>`, `emukeep-switch-<id>-2` and so on). All its `player_N_*` lines
  are removed, also a button you changed by hand under that name. To keep your change, save it in
  Eden under a profile name of your own.
- A player under another name, or none, is left byte for byte. So are the keys the intent sets for
  that game.
- An entry of yours that sets only `player_N_profile_name` for that game stays too. Eden does not open
  the profile it names, so that player gets Eden's keyboard keys, as with any intent that sets the name
  without the buttons. Take the entry out to go back to your general controls.
- The profile in `input/` is kept, and so is the game's file, even when only its section headers
  are left.
- A file or a player that cannot be read is a warning, and the rest is undone. A file that does not
  hold emukeep's name is not judged at all.

Eden must be a target of your intent: keep `emulators/eden.toml`, empty if need be. Without it
emukeep does not touch Eden at all.

`apply --dry-run` says which players it would remove, and `apply` which it did. With `--json` this
is a change of kind `layout_removed`, with `player`, `system` and `game`.

## What is shared between games

Dolphin's ports and remotes are the same for every game: a player on a pad is unplugged in a game
that gives them a keyboard profile too.

### A game's own entry wins

A native entry of one game, under `[game.<id>...]`, wins over a layout: the intent loads beside it,
and `apply` writes your value in that game's file. Here player 2 stays unplugged in one game, though
two pads are connected:

```toml
# emukeep.toml
[layout.switch]
[layout.switch.game.01007300020FA000]
a = "south"
```

```toml
# emulators/eden.toml
[game.01007300020FA000."custom.ini".Controls]
player_1_connected = false
```

One case does not follow this yet. For a game that also has a layout of its own, as above, the
layout's value is still written over yours on some keys of the game's files: the name of its input
profile (Cemu, Dolphin, DuckStation, Eden and PCSX2), RetroArch's bindings and Ryubing's
`use_input_global_config`. Eden's `player_N_connected` is yours.
