# Dolphin and Azahar: files, formats and versions

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.

A fact here was not checked again against upstream unless it says so. Paths in `code` are relative
to `crates/emukeep-core/src/`.

## Dolphin: folders

- A native Dolphin picks its user dir as `UICommon::SetUserDirectory` does: `$DOLPHIN_EMU_USERPATH`,
  else `~/.dolphin-emu` when it exists, else the XDG config and data dirs. The Flatpak is always the
  XDG form, inside `~/.var/app/<id>`.
- Shipped `GameSettings` are under `share/dolphin-emu/Sys` in the Flatpak and `share/dolphin-emu/sys`
  in a distribution's package.
- Saved controller profiles are in `Profiles/<kind>/` of the config dir.
- Dolphin publishes no AppImage.
- Process names are `dolphin-emu` and `dolphin-emu-nogui`. Linux cuts a command name at 15 bytes, so
  the second is listed as `dolphin-emu-nog`.

## Dolphin: Game IDs and disc headers

The 6-character Game ID is read from a disc image's header (`adapters/dolphin/game.rs`,
`id_in_disc`):

| Format | Offset of the ID |
|---|---|
| `.iso`, `.gcm` | 0 |
| `.wbfs` (magic `WBFS`) | `0x200` |
| `.wia`, `.rvz` (magic `WIA\x01`, `RVZ\x01`), which keep a copy of the disc header | `0x58` |

Files whose magic is `01 C0 0B B1`, `CISO` or `AE 0F 38 A2` are compressed with no header at a fixed
place. No ID is read from them.

## Dolphin: codes

(`adapters/dolphin/codes.rs`)

- A code is a `$Name` line and the lines under it, in `[Gecko]` or `[ActionReplay]`.
- `$Name` under `[Gecko_Enabled]` or `[ActionReplay_Enabled]` turns it on. `$Name` under the
  `_Disabled` section turns it off whatever the enabled section says.
- A Gecko code's name ends at a `[` that credits its author: `$60 fps [Ralf]` is `60 fps`.
- `enable` looks for a shipped code in `<ID>.ini`, then `<ABC>.ini`. It does not read `<ID>r<rev>.ini`,
  as a code that only one revision ships would stay off on the others.

## Dolphin: pads

- `GCPadNew.ini` holds `[GCPad1]` to `[GCPad4]`, `WiimoteNew.ini` `[Wiimote1]` to `[Wiimote4]`, and a
  saved profile one `[Profile]`. Dolphin ignores case in sections and keys, and a repeated key keeps
  its last value (`adapters/dolphin/bindings.rs`).
- `Device` of an SDL pad is `SDL/<index>/<name>`, the index counted among pads of that name in SDL's
  order.
- An input of another device is written `` `<device>:<input>` `` in backticks. A name with a space is
  quoted in backticks too.
- `Dolphin.ini [Core] SIDevice<n>`: 6 is a standard controller, 0 empty. `WiimoteNew.ini`
  `[WiimoteN] Source`: 1 is an emulated remote, 0 empty. With the key missing, Dolphin plugs in the
  first player and not the others (`adapters/dolphin/plugging.rs`).
- Dolphin names a DSU device after what the server reports, so its name is not known before it runs.

## Dolphin: layers of a game's settings

Read in `ConfigManager.cpp` and `GameConfigLoader.cpp` (`adapters/dolphin/prune.rs`). The order is
`Dolphin.ini` and `GFX.ini`, then the shipped `<G>.ini`, `<ABC>.ini`, `<ID>.ini` and `<ID>r<n>.ini`,
then the user's files of the same names. Which revision of a game runs is not known.

A game's section names a base file and section (`INIToSectionMap`):

| Game section | Base |
|---|---|
| `Core`, `DSP`, `Display` | `Dolphin.ini`, same name |
| `Video_Hardware`, `Video_Settings`, `Video_Enhancements`, `Video_Stereoscopy`, `Video_Hacks` | `GFX.ini`, without `Video_` |
| `Video` | `GFX.ini [GameSpecific]` |

Some keys are read from elsewhere than the base file of the same name (`INIToLocationMap`):
`Core.ProgressiveScan`, `Core.PAL60`, `Core.HLE_BS2`, `Core.GameCubeLanguage`, `Wii.Widescreen` and
`Wii.Language` (the console's SYSCONF settings among them).

`[Controls]` has no base section. `PadProfileN`, `GBAProfileN` and `WiimoteProfileN` name
`Config/Profiles/{GCPad,GBA,Wiimote}/<name>.ini`, and Dolphin shows a dialog when one is missing.

## Azahar: version of a build

(`adapters/azahar/binary.rs`)

- A release build writes its version into `scm_rev.cpp` (from `src/common/scm_rev.cpp.in`) twice, as
  `BUILD_VERSION` and `BUILD_FULLNAME`: the bare release, such as `2127.1.1`. A dev build holds the
  repository's name and a commit there, which is no version.
- Up to 2124 the first release of a series is the bare number (`2124`), and so are its pre-releases
  (`2124-rc1`).
- A binary holds other numbers too (`1.2.3`, `0100`). So a version starts with a four-digit release
  series from 2100.
- In an AppImage the binary is `usr/bin/azahar`, and there is no metainfo.

## Azahar: folders

- Config: `$XDG_CONFIG_HOME/azahar-emu`, else `~/.config/azahar-emu`. Cheats, mods, textures, NAND
  and SD card: `$XDG_DATA_HOME/azahar-emu`, else `~/.local/share/azahar-emu`
  (`FileUtil::GetUserDirectory` and `SetUserPath` in `common/file_util.cpp`). The Flatpak has its own
  under `~/.var/app`.
- Portable mode (a `user` folder in the working directory) and the Citra and Lime3DS folders are not
  followed.

## Azahar: ids and per-game files

- A game is its title id written `{:016X}` from the id its loader reads (`citra_qt.cpp`). It names
  `custom/<TITLEID>.ini`, `cheats/<TITLEID>.txt`, `load/mods/<TITLEID>` and
  `load/textures/<TITLEID>`.
- An update (`0004000E...`) or DLC (`0004008C...`) id names content of an application: Azahar reads no
  file of that name.
- Azahar loads one mods folder and one textures folder per game, with no name inside to tell two
  packs apart.
- A game's file may hold only what `QtConfig::ReadValues` reads when it is not global, and
  `SaveValues` writes only that (`citra_qt/configuration/config.cpp`). `Controls`, `Camera`,
  `Data Storage`, `Miscellaneous`, `Debugging`, `WebService`, `VideoDumping` and `UI` (with `Paths`,
  `GameList`, `Multiplayer`, `Shortcuts`, `UILayout`) are read `if (global)`, so a game's file is
  silently ignored there. The one exception is `[UI] Paths\screenshotPath`, a `SwitchableSetting`.
  Some keys of other sections cannot be switched per game either (`[Core] use_cpu_jit`,
  `[Layout] custom_top_x`); emukeep has no table of those (`adapters/azahar/sections.rs`).
- Qt reads a text value as true unless it is empty, `0` or `false`. `[Utility] custom_textures` is
  off when it is not set.

## Azahar: cheat files

Read as `GatewayCheat::LoadFile` does (`core/cheats/gateway_cheat.cpp`,
`adapters/azahar/cheats.rs`).

- A line starting with `[` starts a cheat. Its name is the line without its first and last
  character.
- A line starting with `*` is a comment. `*citra_enabled` turns on the cheat it is under. The other
  lines are code. Spaces around a line and NUL bytes do not count.
- A name with no code line is no cheat. A marker under it carries over to the next cheat that has
  code, as the reader keeps its flag until it stores one.
- Azahar rewrites the file when a cheat is switched in its window.

## Azahar: controls

- `[Controls]` keeps input profiles as `profiles\<N>\<input>`, N from 1. `profile` counts from 0, so
  profile `profile` + 1 is active. The array grows with `profiles\size`.
- Binding names are `Settings::NativeButton::mapping` and `NativeAnalog::mapping` in `settings.h`.
- A stick's default deadzone is `0.100000`.
- `motion_device`: `engine:sdl` reads the pad's sensors, `engine:cemuhookudp` the DSU server of the
  `udp_input_*` settings (EmuDeck's `GyroDSU`), and the default
  `engine:motion_emu,update_period:100,sensitivity:0.01,tilt_clamp:90.0` tilts with the mouse.
- `resolution_factor` counts the top screen's 240 lines: `5x Native` is 2000x1200.

## Azahar: process and probe

- An AppImage's command name is `AppRun.wrapped`. Observed: the executable is `usr/bin/azahar` under
  a mount named after the image, and the AppImage's runtime is a second process.
- A probe turns `[Data%20Storage] use_custom_storage` off, as a copied config with it on would open
  the user's own NAND and SD card (`ReadDataStorageValues`). The other seed and the migration prompt
  are in [the headless probing research](20-headless-probing-steamos.md).

## Controller ids: reading them

- Eden and Azahar write an SDL input as a pack of `key:value` fields with `engine:sdl`, `guid` and
  `port`, the number among pads with the same guid. A pack with no `port` means 0
  (`adapters/bindings/pack.rs`).
- Qt writes `key\default=true` beside a key when the default is used and the written value is not. A
  value with a comma is in quotes. A repeated key keeps its last line (`adapters/bindings/qt.rs`).
- A Cemu controller profile may not be UTF-8.
- The written forms per emulator are in [the binding schema research](19-binding-schemas.md) and
  [the Ryujinx GUID research](15-ryujinx-guid-order.md).
