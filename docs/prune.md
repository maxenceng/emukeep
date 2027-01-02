# prune

`emukeep prune [TARGET...] [--apply] [--force] [--json]` finds what a per-game file holds that
changes nothing, and what it names that is not there. It is a dry run: nothing is written unless
`--apply` is given. It exits 0 whether or not it finds anything; a refusal or a failed write exits
non-zero, as `apply` does.

It judges Dolphin, PCSX2, DuckStation, Cemu, Eden, Azahar, Ryubing and RetroArch. The generic file
targets, RPCS3 and shadPS4 (whose per-game entries are patches), EmuDeck and ES-DE have no per-game
settings to judge and are skipped, with that said.

## What is listed

- **Redundant overrides**: a key the emulator would read the same without it, judged through every
  layer under the file. A key stays when it is pinned (the intent sets it), when a shipped per-game
  default under it has another value, or when the value below it is a built-in default emukeep does
  not know.
- **Missing-profile references**: a key naming a controller profile the emulator does not find.
  `--apply` removes the key. A reference the intent pins is reported as pinned and kept.
- A per-game file with no key left is deleted, except where the emulator would then read another
  file (Cemu, when it ships a profile for the title).

## What is judged, per emulator

| Emulator | File | Layers under it | References |
|---|---|---|---|
| Dolphin | `GameSettings/<ID>.ini` | the user's `GAL.ini`, `G.ini`, Dolphin's shipped files, then the config files | `PadProfileN`, `GBAProfileN`, `WiimoteProfileN` in `[Controls]` |
| PCSX2 | `gamesettings/<serial>_<crc>.ini` | the input profile the game names, then `PCSX2.ini` | `InputProfileName` |
| DuckStation | `gamesettings/<serial>.ini` | the input profile (unless the game keeps its own controls), then `settings.ini` | `InputProfileName` |
| Cemu | `gameProfiles/<id>.ini` | none: Cemu reads this file or the one it ships, never both, so a missing key is a built-in value (only `graphics_api` reads `settings.xml`) | `controllerN` |
| Eden, Azahar | `custom/<id>.ini` | `qt-config.ini`, for each setting whose `use_global` is off | none (see below) |
| Ryubing | `games/<id>/Config.json` | none: judged whole | none |
| RetroArch | `<Core>/<name>.cfg` | the core's override, then `retroarch.cfg` | none |

PCSX2's and DuckStation's game databases are applied after the settings are read, so they are no
layer under the game's file.

Controller settings do not always follow those layers. DuckStation reads its pad types, bindings,
multitap, input sources and hotkeys from one file alone (the profile, the game's file or
`settings.ini`), so a game's own controller key is always kept. PCSX2 reads hotkeys from the game's
file over `PCSX2.ini`, leaving the profile out unless the profile sets `UseProfileHotkeyBindings`.

### Eden's players

In a game's own config Eden does not load the profile a `player_N_profile_name` names: the name is
a label and the bindings are read from the same file. Eden gives a player's keys no `use_global`
line, and puts a missing button on the keyboard, so removing one is never without effect. No
`player_N_*` key of an Eden game's file is listed or removed, also when an older file has a
`use_global` line on it, and also when the game's layout has left the intent (`apply` removes that,
[not `prune`](layouts.md#a-games-layout-you-take-out)).

### Files read one at a time

RetroArch reads one `.opt` and one `.rmp` file (the game's, else the folder's, else the core's), so a
key of one is never judged alone: the file is deleted whole, and only when it equals the file
RetroArch would read next and every other such file of the core does too. A game's file differing in
one key stays whole. RetroArch's `.cfg` overrides stack and are judged key by key; a game's file
and a content folder's are named alike, so a key stays when another file of the core's folder holds
it with another value. Ryubing's per-game `Config.json` replaces the global one, and a key it lacks
reads as 0, false or null: it is deleted only when every value equals the global config.

## Backups

`--apply` copies each file it changes or deletes into `$XDG_STATE_HOME/emukeep/backups/prune/<run>/`
(else `~/.local/state/emukeep/...`), through the store `update` keeps its own backups in, with the
path of each file recorded in a manifest, and prints that folder. A target whose backup fails is
not changed. There is no undo command: put a file back by copying it.

## Running emulators

`--apply` refuses a target whose emulator runs, with the refusal `apply` gives, and still prunes
the others. The dry run works while an emulator runs.
