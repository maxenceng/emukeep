# Ryubing settings

What to know when writing `emulators/ryubing.toml`. Every setting is a key of `Config.json`,
globally or for one game.

## Settings that take a number

Ryubing stores most choices as a word (`aspect_ratio = "Fixed16x9"`), but these four as a number.
A name is refused for them. The numbers are the same in 1.3.3, 1.4.0 and Canary 1.4.15.

| Key | Number | Meaning |
|---|---|---|
| `vsync_mode` | `0` | Switch: the console's 60 Hz |
| | `1` | Unbounded: no limit |
| | `2` | Custom: the rate in `custom_vsync_interval` |
| `hide_cursor` | `0` | Never |
| | `1` | When idle |
| | `2` | Always |
| `dram_size` | `0` | 4 GiB |
| | `1` | 6 GiB |
| | `2` | 8 GiB |
| | `3` | 12 GiB |
| | `4` | 4 GiB, applet development layout |
| | `5` | 4 GiB, system development layout |
| | `6` | 6 GiB, applet development layout |
| `multiplayer_mode` | `0` | Disabled |
| | `1` | LDN through Ryubing's server (`LdnRyu`) |
| | `2` | LDN on the local network (`LdnMitm`) |

## What is refused

- **A value of the wrong type, or a word the installed version does not have.** From 1.4.0, one
  value Ryubing cannot read makes it set the whole file aside and start on defaults. On a version
  emukeep has not checked, an unlisted word is written with a warning, and so is a controller's word
  (`controller_type`, a button) on any version.
- **A whole number too large for the setting**, such as a `gdb_stub_port` above 65535.
- **`{ unset = true }`.** Ryubing reads a missing key as 0, false or nothing, not as its default.
- **`version`.** Ryubing raises it when it migrates the file.
- **For one game, a key Ryubing reads only from the global file**, such as `hotkeys`, `game_dirs` or
  `start_fullscreen`.

## Games

A game is named by its base title id in lower case, such as `01007300020fa000`. Ryubing reads a
game's `Config.json` instead of the global one, so a new one starts as a copy of the global config
that keeps using the global controllers. Global entries are also written to the games the intent
has entries for. A game with only mods or cheats keeps the settings it has.

Enabling a name that is both a mod and a cheat of the game is refused: rename the mod's folder.
