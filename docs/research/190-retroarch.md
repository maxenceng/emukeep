# RetroArch: facts from the code's comments

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.
A fact here was not checked again against upstream unless it says so. Paths are under `crates/emukeep-core/src`.

## Version in the binary (`adapters/retroarch/binary.rs`, `scan`)

- `retroarch.c` prints the capabilities (`RARCH_LOG_OUTPUT`) from one format string: `[INFO] Version: <PACKAGE_VERSION>`, then `[INFO] Git:` or `[INFO] Built:` on a line of its own. The binary holds the version between those markers.
- That string is part of a longer one, so the version is not a string of its own.
- The binary holds other versions too (the Qt build's user agent, a library's). They are not RetroArch's.
- The Flatpak ships a stale `com.libretro.RetroArch` metainfo that lists only 1.9.11, beside the current one (the 1.22.2 fixture).

## Where `retroarch.cfg` is (`adapters/retroarch/installs.rs`)

- `open_default_config_file` in `configuration.c`: `$XDG_CONFIG_HOME/retroarch`, else `~/.config/retroarch`, and when that is not there `~/.retroarch.cfg`. The Flatpak has its own folder under `~/.var/app`.
- An AppImage with a `<name>.AppImage.home` folder beside it runs with that folder as its home.
- The AppImage holds the binary at `usr/bin/retroarch`.

## How a cfg is read (`adapters/retroarch/kv.rs`)

- `libretro-common/file/config_file.c`: a line is `key = value`, the value quoted or not. A `#` outside quotes starts a comment. The first line with a key counts.
- A boolean is `true` or `1`, `false` or `0`.

## Folders (`adapters/retroarch/folders.rs`)

| Setting | Holds | Unset (`config_set_defaults`, `platform_unix.c`) |
|---|---|---|
| `rgui_config_directory` | overrides, options, shader presets | `config` under RetroArch's folder |
| `input_remapping_directory` | remaps | `config/remaps` |
| `cheat_database_path` | cheats | `cheats` |

- A config folder that is set but empty, or `default`, is the folder `retroarch.cfg` is in (`fill_pathname_application_special`).
- An empty remaps or cheats folder means RetroArch loads none.
- `~` is the home (`fill_pathname_expand_special`). A path starting with `:` is relative to the application. Another relative path is read against RetroArch's working directory.

## Cores (`adapters/retroarch/cores.rs`)

- A `.info` file names a core with `corename = "<Core>"`. The folders are `libretro_info_path` and what the install ships.
- The per-core folders are named after the core's `library_name`. For the cores read, the info file calls it `corename`.
- A core installed but never run has the info file only. One removed after it ran has its folder only. Some folders match no info file (`dolphin_emu`).

## Per-core, per-folder and per-game files

- Names: `<Core>.cfg` (override, `config_load_override`), `<Core>.opt` (options, `runloop_init_core_options_path`), `<Core>.rmp` (remaps, `config_load_remap`). A content folder's file is `<Core>/<folder>.<ext>`, a game's `<Core>/<content name>.<ext>`. The content name is `path_basename` of the content path.
- One options file and one remap file are read, the narrowest found: game, else folder, else core. They are never merged, so a key a narrower file lacks has the core's default.
- `retroarch-core-options.cfg` is read when no narrower options file is there and the core has none of its own.
- `.cfg` overrides stack over `retroarch.cfg`: core, then folder, then game.

## Switches that stop a file being read (`adapters/retroarch/refuse.rs`)

| Kind | Read only when | Default (`config.def.h`) |
|---|---|---|
| any override | `auto_overrides_enable` (`runloop.c`, before `config_load_override`) | on |
| game or folder `.opt` | `game_specific_options` | on |
| core `.opt` | `global_core_options` is off | off |
| `.rmp` | `auto_remaps_enable` on | on |
| `.rmp` | `input_remap_sort_by_controller_enable` off (on puts remaps in a folder named after the controller) | off |

- `runloop_event_init_core` reads `auto_overrides_enable` first, then loads the overrides, then reads the other switches. So an override may set the others but not the first.

## Cheats and shader presets (`adapters/retroarch/content.rs`)

- Cheats: `<cheat folder>/<Core>/<game>.cht` (`cheat_manager_get_game_specific_filename`), applied after the game loads only with `apply_cheats_after_load = true`.
- Shader auto preset: `<config folder>/<Core>/<game>.slangp` (`video_shader_parse.c`), needs `video_shader_enable` and `auto_shaders_enable`.

## Saves and states (`adapters/retroarch/saves.rs`)

Read from `runloop_path_set_redirect`, not observed on an install with disc-named saves.

1. Start from `savefile_directory`, or the content's folder when that is empty or `savefiles_in_content_dir` is on.
2. Add the content folder's name when `sort_savefiles_by_content_enable` is on.
3. Add the core's library name when `sort_savefiles_enable` is on.

States follow the same steps with the `savestate` settings. Overrides and options are under `<config folder>/<library name>/`, remaps in the remaps folder.

## Pads and joypad driver

- Player N's pad is `input_player<N>_joypad_index`: its position among the pads the joypad driver lists, `-1` for none. It names no pad (`adapters/retroarch/bindings.rs`).
- RetroArch has at most 16 players and reads those up to `input_max_users`.
- Button numbers depend on `input_joypad_driver`. The layout's numbers are the `sdl2` driver's. A config not yet written means the default driver, `udev`. EmuDeck sets `sdl2` (`adapters/retroarch/layout.rs`, `mod.rs`).
- Hotkeys: one enable button (`input_enable_hotkey_btn`), and each action is that button plus one other input.
- A config RetroArch writes has keyboard bindings too, such as `input_player1_a = "x"` and
  `input_exit_emulator = "escape"`.

## Core resolution options (`adapters/retroarch/keys.rs`, `display.rs`)

Read from each core's `libretro_core_options.h` and where the core reads the option.

| Core | Option | Commit read | Sizes offered |
|---|---|---|---|
| Beetle PSX HW (`beetle-psx-libretro`) | `beetle_psx_hw_internal_resolution` | `fe45fdf94b` | `1x(native)`, `2x`, `4x`, `8x`, `16x` of 240 lines |
| SwanStation (`swanstation`) | `swanstation_GPU_ResolutionScale` | `c79458aa0b` | |
| Flycast (`flycast`) | `reicast_internal_resolution`, later `flycast_internal_resolution` | `ec8e714899` | `WxH`, 4:3, from 320x240 |
| Mupen64Plus-Next (`mupen64plus-libretro-nx`) | `mupen64plus-43screensize`, `mupen64plus-169screensize`, `mupen64plus-parallel-rdp-upscaling` | `8623e490a8` | `WxH`; the 16:9 list also holds ultrawide sizes |
| melonDS | `melonds_opengl_resolution` | `4081e8358e` | |
| melonDS DS (`melonds-ds`) | `melonds_opengl_resolution` | `f394adbacb` | |

- SwanStation renamed `duckstation_GPU.ResolutionScale` in commit `bc5f6c8d` (2023-02-24). A `SwanStation.opt` that still holds the old key is ignored by the core. This supersedes the key name in [research 13](13-resolution-and-aspect-keys.md).
- A Flycast release renamed the `reicast_` options to `flycast_`. The options file tells which one the installed core writes.
