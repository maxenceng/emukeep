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

[hotkeys]
quit = ["back", "start"]
```

## Systems and controls

`[layout.<system>]` is accepted for `gamecube`, `wii` (Remote, Nunchuk and Classic Controller),
`wiiu`, `switch`, `3ds`, `ps1`, `ps2` and `retropad` (RetroArch). An unknown system, control,
element or family, or a game id the emulator would not take, is refused when the intent loads, and
the message lists the valid ones. Elements are SDL3's positional names: `south`, `east`, `west`,
`north`, `dpad_up` ..., `l1`, `r1`, `l2`, `r2`, `l3`, `r3`, `back`, `start`, `guide`, `misc1`,
`paddle1` ... `paddle4`, `touchpad`, `left_stick`, `right_stick` and a direction of either stick.

Every system ships a default layout. An entry in `[layout.<system>]` changes one control; a family
override beats it and a game override beats the family's. `nintendo = "positions"` (default) makes
the emulated A the button on the right whatever is printed on the pad; `"labels"` makes it the
button SDL labels A on the player's pad.

## Hotkeys

`quit`, `menu`, `save_state`, `load_state`, `next_slot`, `previous_slot` and `fast_forward`, each
a list of elements pressed together. The defaults are EmuDeck's: Share+Options, Share+R3,
Share+R1, Share+L1, Options+R1, Options+L1 and Share+R2. An action is written where the emulator
has a controller hotkey for it and left out where it has none. Quit for Cemu and Azahar is left to
`launch`. Any other hotkey is a native entry on the emulator's own key.

## Players

Up to four. Under Steam they follow Steam Input's slots; otherwise external pads come before
built-in ones. `players = [...]` in the intent, or `EMUKEEP_PLAYER1=<family>`, forces the order; a
family with no connected pad is skipped with a warning.

## What apply does

- Keyboard and mouse bindings of the players written are removed unless `keep_keyboard = true`.
- A per-game layout is a named profile `emukeep-<system>-<id>` that the game's own file selects.
  Azahar has no per-game input, so it warns and the system's layout applies. RetroArch writes a
  game's layout into the game's existing override file of each core.
- Eden's joystick numbers come from the pad's SDL mapping, and a pad SDL has no mapping for is
  refused. Ryubing's face buttons use SDL's labels. Cemu writes player 1 as the GamePad (`controller0.xml`) and players 2 to 4 as Wii U Pro Controllers (`controller1.xml` to `controller3.xml`).
- The Switch controller is a Pro Controller when docked, and Handheld only when undocked with the
  Deck's built-in pad as player 1. The docked flag is the display profile named by
  `apply --profile <name>`, else `default`.
- With EmuDeck's AutoMap on for an emulator (Dolphin, Cemu, Ryubing) its layouts are refused with
  a reason pointing at the toggle, unless an intent entry turns it off in the same run.
- With no pad listed, or SDL3 unavailable, PCSX2, DuckStation and RetroArch layouts are still
  written by position; Cemu, Eden, Azahar, Ryubing and Dolphin skip theirs with a warning and the
  rest of the target is written. `emukeep doctor` reports this need under `apply / prune`.
- A file a layout wrote is read back after saving; if it does not read back as staged, every file of the target is put back.
- A second `apply` with the same pads changes nothing.
