# Eden and Ryubing: facts from the code's comments

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.
A fact here was not checked again against upstream unless it says so. Paths are under `crates/emukeep-core/src`.

## Eden: version and folders

- `CMakeModules/GenerateSCMRev.cmake` writes `BUILD_FULLNAME` into `scm_rev.cpp`: repository name, space, version, space (`Eden v0.2.1 `). A dev or nightly build has a commit hash and a branch (`Eden Nightly 3c303d6a1b-master `) (`adapters/eden/binary.rs`). The AppImage layout is in [research 20](20-headless-probing-steamos.md).
- The app id is `dev.eden_emu.eden`. Tags before 0.0.4 name the metainfo `org.eden_emu.eden` (`adapters/eden/installs.rs`).
- `Common::FS::PathManagerImpl::Reinitialize`: config in `$XDG_CONFIG_HOME/eden` when absolute, else `~/.config/eden`. Keys, mods and saves in `$XDG_DATA_HOME/eden`, else `~/.local/share/eden`. A `user` folder in the working directory turns on portable mode.
- `qt-config.ini [Data%20Storage] load_directory` moves the mods folder. Empty, missing or `\default=true` means `load` of the data folder.

## Eden: `qt-config.ini`

- A line whose `\default` is `true` is read as the default, not as its value.
- Read and saved from the global file only (`frontend_common/config.cpp` `ReadValues`/`SaveValues` under `if (global)`: data storage, add-ons, web service, miscellaneous. `qt_common/config/qt_config.cpp`: UI, paths, shortcuts, multiplayer). A game's file holding one is silently ignored (`adapters/eden/sections.rs`). Which keys of the other sections cannot be set per game was not listed.
- `[DisabledAddOns]` (`Config::SaveDisabledAddOnValues`) is a Qt array of games, each with the title id in decimal and an array of disabled mod names. Arrays count from 1. `PatchManager` loads every mod of a game that is not listed (`adapters/eden/addons.rs`).

```text
[DisabledAddOns]
size=1
1\title_id\default=false
1\title_id=72057594037993472
1\disabled\size=1
1\disabled\1\d\default=false
1\disabled\1\d=First
```

## Eden: players

- `settings_input.cpp` (`NativeButton`, `NativeAnalog`, `NativeMotion`, `NativeVibration`): keys `player_N_<name>` in `[Controls]`, 8 players from 0. A saved profile `input/<name>.ini` has them without the prefix.
- `type` is 0 for the Pro Controller and 4 for Handheld.
- A player above the first is unplugged when `player_N_connected` is missing or default.
- A game's file gives a player its own inputs only when it names a profile (`player_N_profile_name`). Otherwise Eden reads the global inputs (`QtConfig::ReadQtPlayerValues`). The game's `connected` is read only for such a player.
- The controller shortcut to exit is `[UI] Shortcuts\Main%20Window\Exit%20Eden\Controller_KeySeq`, a sequence of Switch button names.
- The DSU motion string EmuDeck writes has the server's address as its guid: `guid:0000000000000000000000007f000001` (127.0.0.1).

Keyboard defaults (`QtConfig::default_buttons`), Qt key codes, 0 is no key (`adapters/eden/unplug.rs`):

| Keys | Codes |
|---|---|
| `button_a`, `b`, `x`, `y` | 67, 88, 86, 90 |
| `button_lstick`, `rstick`, `l`, `r`, `zl`, `zr` | 70, 71, 81, 69, 82, 84 |
| `button_plus`, `minus`, `home` | 77, 78, 0 |
| `button_dleft`, `dup`, `dright`, `ddown` | 0x01000012, 0x01000013, 0x01000014, 0x01000015 |
| `lstick` up, down, left, right | 87, 83, 65, 68 |
| `rstick` up, down, left, right | 73, 75, 74, 76 |

A stick on the keyboard is `engine:analog_from_button` with `up:engine$0keyboard$1code$0<code>$1` and so on. Eden saves these defaults as the player's own values (`\default=false`).
- A player's keys carry no `use_global` line in a game's file, unlike the settings Eden can switch per game
  (`adapters/eden/plain.rs`).
- With a profile named, the bindings are read from the game's file too, and the profile of that name is not opened.
  Seen on Eden 0.2.1: starting a game rewrites its file, keeps valid bindings, and turns each missing one, or one
  without `\default=false`, into a keyboard key. Opening and closing Eden without a game changes nothing.
- Seen on Eden 0.2.1: input stopped in one run with the separate handheld player, `player_8`, so emukeep never writes
  it. Handheld is `player_0_type=4`.

## Ryubing: version (`adapters/ryubing/binary.rs`)

- The executable carries the version resource of each assembly, in UTF-16LE: `ProductName`, the assembly's name, `ProductVersion`, `<major>.<minor>.<patch>+<commit>` (`1.4.15+5716537`). Read from the tarballs of Canary 1.4.15, stable 1.4.0 and 1.3.3.
- Libraries have their own blocks. Only the product `Ryujinx` is Ryubing's. A block is under 100 bytes.
- `ReleaseInformation.BuildVersion`, shown in the About window, cannot be told from other text in the file.
- In the binary's resource block a header byte may leave the next text on an odd offset. So the reader steps
  one byte when it is not inside a text, and two when it is (`utf16_runs`).

## Ryubing: `Config.json`

Paths, per-game files, pad ids and the keyboard fallback are in [research 6](6-ryubing-config-and-emudeck.md).

- From 1.4.0 a value Ryubing cannot read renames the file `.invalid`. Through 1.3.3 an unknown enum word falls back to the enum's first (`adapters/ryubing/entries.rs`).
- `System.Text.Json` refuses a whole number that does not fit the property (`int`, `long`, `ushort`, `uint`) as it does a wrong JSON type (`adapters/ryubing/schema.rs`).
- `JsonHelper` spells keys in snake case with an upper-case run as one word (`GCLowLatency` is `gclow_latency`).
- `vsync_mode`, `hide_cursor`, `dram_size` and `multiplayer_mode` have no string converter in any version. No key has two types across 1.3.3, 1.4.0 and Canary 1.4.15.
- `ConfigurationState.Load` takes some keys from the global file only (`shouldLoadFromFile ? ...`, "Get from global config only"). The list is the same at 1.3.3, 1.4.0 and Canary 1.4.15 and is in `adapters/ryubing/globals.rs`, `GLOBAL_ONLY`. A nested object counts by its own name (`window_startup`, `gui_columns`).
- `Program.ReloadConfig` uses `Config.json` beside the executable when there is one. Flatpak sets `XDG_CONFIG_HOME` itself, and `/app` is read-only, so it has no `portable` folder.
- EmuDeck makes a game's `games/<title id>/Config.json` a link into its storage.
- The AppImage holds the executable at `usr/lib/Ryujinx` (`build-appimage.sh`). EmuDeck unpacks the tarball to `~/Applications/publish`, with `libSDL3.so` beside the executable.
- `PlayerIndex` is eight players and `Handheld`. A missing `use_input_global_config` reads as false.
- A pad item with a stick that has no range is dead, and an item with no `motion` is refused (`adapters/ryubing/layout.rs`).

## Ryubing: mods and cheats

- `ModLoader` finds `mods/contents/<title id>` without case and loads every mod unless `games/<title id>/mods.json` has it disabled: `enabled = modData?.Enabled ?? true`, matched by `path` as Ryubing spelled it. An entry without `enabled` reads as false (`adapters/ryubing/mods.rs`).
- A cheat file is `cheats/<16 hex build id>.txt`. `ModLoader.QueryCheatsDir` skips other `.txt`, `enabled.txt` among them.
- Lines are read trimmed, a byte order mark skipped. A line starting with `[` starts a cheat and must end with `]` and have 3 characters or more. Another such line ends the file there and loses the cheat before it too. A cheat with no instructions does not count (`adapters/ryubing/cheats.rs`).
- A cheat is named `<name Cheat>`. `cheats/enabled.txt` turns it on with `<BUILD ID in upper case>-<name Cheat>` (`TamperMachine`).
