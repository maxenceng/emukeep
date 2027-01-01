# Where the version tables' facts come from

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on
2027-01-01, when comments were removed.

A fact here was not checked again against upstream unless it says so. The tables are
`adapters/version/shipped/data/<emulator>.toml`. Why a range ends where it does is in
[ADR 18](../adr/0018-apply-check-update-and-doctor-judge-a-run-by-one-path.md). A range runs from
`from` up to, not including, `until`.

## Azahar (`azahar.toml`)

Repository: <https://github.com/azahar-emu/azahar>. Read from source: release tags 2120 to 2127.1.1 and
2128.0-alpha1, files `src/common/settings.h`, `src/common/settings.cpp` and
`src/citra_qt/configuration/config.cpp`.

- Tags are `<year>.<n>[.<m>]`, pre-releases `-alphaN`, `-betaN`, `-rcN`. Tags up to 2124 have no minor
  number, and a pre-release is always written with one (`2124-rc1` is `2124.0-rc1`).
- The newest range of each key ends at 2128.0-alpha2, the first version not read. A bound such as
  2128.0-beta1 would take pre-releases unread: `antialiasing` came between the alphas and the first
  release candidate of 2127.0. The first range starts at 2120, the oldest tag.
- Enums are stored as the enum value's number, in `qt-config.ini` and, being `SwitchableSetting`, in
  `custom/<TITLEID>.ini` (logical name `custom.ini`).
- Names are the enum's, lower-cased, `_` between words, without a layout's `Screen` or `Layout`:
  `hybrid` is `HybridScreen`, `custom` is `CustomLayout`, `side_by_side` is `SideScreen`, `none` is
  `NoFilter`.

| Row | Fact |
|---|---|
| `GraphicsAPI`, `LayoutOption`, `TextureFilter` | Compared by value at every tag, unchanged since 2120 |
| `LayoutOption` | `SeparateWindows` is desktop only: Android has no value 4 and its `HybridScreen` is 4 (`#ifndef ANDROID`). The tables are the desktop's |
| `AntiAliasingMethod` | First in 2127.0-rc1. The 2127.0 alpha tags lack it |
| `use_vsync` | Commit 4574b9156 "Move VSync setting key from `use_vsync_new` to `use_vsync`", 2025-11-29 ("resets the VSync setting for all existing user configurations"). Tags 2120 to 2123.4.1 hold `SwitchableSetting<bool> use_vsync_new`; first tag with the commit is 2124-rc1. No version from 2124-rc1 reads the old name |
| `turbo_speed` (not tabled) | An Android string resource (`strings.xml`, 2120.3 only). No desktop release has had it |
| `resolution_factor` cap | `SwitchableSetting<u32, true> resolution_factor{1, 0, <max>}` in `settings.h`: 10 up to 2126.0, 18 from 2126.1 to 2128.0-alpha1. The 2126.1 pre-releases offer 18 too and are held to 10, which they also take |
| SDL | SDL2 (`src/input_common/sdl/sdl_impl.cpp`, inherited from Citra) in every release. No hint that changes which pads exist |

## Cemu (`cemu.toml`)

Repository: <https://github.com/cemu-project/Cemu>. Only SDL is tabled. Read from source:
`src/input/api/SDL/SDLControllerProvider.cpp` and `CMakeLists.txt` at v2.0-94, v2.1, v2.6 and master
cf79c58 (2026-12-21).

- Every release up to 2.6 reads SDL2.
- Master moved to SDL3 in f3fecba "Migrate from SDL2 to SDL3 3.4.2" (2026-05-08), after 2.6. Assumed,
  not observed: the next release, which Cemu's release workflow numbers 2.7, reads SDL3.
- A build with no version (a commit hash) gets the newest row.
- The tabled hints are those that decide which HIDAPI driver opens a pad, which changes its GUID. Cemu
  also sets background events, enhanced reports and rumble, which change no pad.

## Dolphin (`dolphin.toml`)

Repository: <https://github.com/dolphin-emu/dolphin>. Read from source: every release tag from 2407 (the
first `YYMM` one) to 2612, and master c0e9ed325a (2026-12-30). Settings and enums are in
`Source/Core/Core/Config/` and `Source/Core/VideoCommon/VideoConfig.h`.

- The newest range of each key ends at 2701. That takes in hotfixes and dev builds of 2612
  (`2612-114`). A 2612 dev build made after that commit is inside the range unread.
- Builds before 2407 (`5.0-NNNNN`) are not vouched for.
- A hotfix holds what its release holds. A dev build holds what master held at that commit count. It
  follows every release of its month, hotfixes included, as a hotfix branch is not in master.

| Row | Source and first version |
|---|---|
| `AspectRatio` | `Config::GFX_ASPECT_RATIO` (`Core/Config/GraphicsSettings.cpp`), index of `enum class AspectMode`. Same line for line at 2407, 2409, 2412, 2503, 2506, 2509, 2512, 2603, 2606, 2609b, 2612, master. Custom and Raw (41b19e262f, 2023-12-18) predate 2407 |
| `ShaderCompilationMode` | `Config::GFX_SHADER_COMPILATION_MODE`, index of `enum class ShaderCompilationMode`. Same tags as above |
| `UseFFV1` dropped | `GFX_USE_FFV1` in 2412, not in 2503. Replaced by Ut Video (PR 13233, merged 2025-01-05) |
| `AudioStretch`, `AudioStretchMaxLatency` dropped | `MAIN_AUDIO_STRETCH[_LATENCY]` in 2503a, not in 2506. Granule synthesis replaced them with `AudioBufferSize`, `AudioFillGaps`, `AudioPreservePitch`, no mapping (PR 13352, merged 2025-03-14) |
| `GBA Threads` dropped | `MAIN_GBA_THREADS` in 2603a, not in 2606. GBA cores always run threaded (26583fd026, 2026-04-02) |
| `BBDumpPort` dropped | `MAIN_BB_DUMP_PORT` still in 2609b. b4c90227c1 "Remove BBDumpPort feature." (2026-11-12) is on master, 207 commits after 2609: first without it is dev build `2609-207`, first release 2612 |
| `InternalResolution` cap | `MaxInternalResolution` (`GFX_MAX_EFB_SCALE`), default 12 at 2407, 2609b, 2612, master |

SDL (`Source/Core/InputCommon/ControllerInterface/SDL/SDL.cpp`, every tag 2407 to 2612). Only hints that
change which pads SDL lists, or how, are kept.

- SDL2 up to 2506. SDL3 from 2509 (6da3f5f26a "InputCommon: Update to use SDL3", 2025-06-07).
- From 2512, `SDL_JOYSTICK_HIDAPI_GAMECUBE` is 1 unless a Wii U GameCube adapter is set on a serial
  port, in which case Dolphin drives it itself and sets 0.
- From 2603 the hints are config values in `[SDL_Hints]` of `Dolphin.ini`, whose defaults combine the
  Joy-Cons into one pad, held sideways. The table holds the defaults.

## DuckStation (`duckstation.toml`)

Repository: <https://github.com/stenzek/duckstation>. Read from source: the commit on each side of every
change below, and master ada62605 (build 13173). Settings are read in `src/core/settings.cpp`.

- Enums are stored by name (`Renderer = Vulkan`), so there are only renames and dropped keys.
- A version is the commit count since tag `0.1` (`git rev-list --count 0.1..<commit>`): `0.1-13119`, on a
  release tag `v0.1-12640`. A boundary is the count of the commit that changed the source, so that build
  is the first with the change. Rolling `latest` and `preview` count the same way.
- `GameSettings.ini` layers the same sections over `settings.ini`, so each row is written for both.
- None of the dropped keys is converted on load: the commit and master mention the key nowhere else.

| Row | Commit, date, build |
|---|---|
| `PGXPDepthClearThreshold` first read | aa154327, 2020-12-23, 2641 |
| renamed `PGXPDepthThreshold` ("changed range"), old value not read | 2bfbec3e, 2025-03-07, 8722 |
| `DMAMaxSliceTicks`, `DMAHaltTicks`, `GPUMaxRunAhead` first read | 940b725c1, 2020-04-29, 780 |
| renamed `DMAMaxSliceCycles`, `DMAHaltCycles`, `GPUMaxRunAheadCycles` | 4360c2c67, 2026-11-07, 12674. 389927b9c (12673) only stopped saving the old names, which it still reads |
| `[Display] StretchVertically` removed | 64d3716cf, 2025-02-02, 8568 |
| `[GPU] TrueColor`, `ScaledDithering` replaced by `DitheringMode`; `AccurateBlending` dropped with no replacement (added by 2a617c505, build 7208) | 2311c8d28, 2025-03-22, 8791 |
| `[Display] CustomAspectRatioNumerator`, `Denominator` no longer read; `AspectRatio` holds `4:3` itself | 6c1ee0ca8, 2025-09-28, 9813 |
| `[Console] Enable8MBRAM` replaced by `[CPU] RAMSize` (`Default`, `4MB`, `8MB`, `16MB`) | 37f378220, 2026-11-01, 12570 |
| `ResolutionScale` cap | Source allows 32 (`GPU_MAX_RESOLUTION_SCALE`, `src/core/gpu.h`, build 13173). At most 16 is written, as older builds' limits were not read |

SDL (`src/util/sdl_input_source.cpp`, `CMakeModules/DuckStationDependencies.cmake`; read at 0.1-8521,
0.1-8522, 0.1-9484, master 2bfeb045 = 0.1-13337).

- SDL2 up to 0.1-8521. SDL3 from 0.1-8522 (4e97420b3 "InputManager: Switch to SDL3", 2025-01-24).
- The Wii U Pro and DualShock 3 HIDAPI drivers are on throughout. From 0.1-9484 (54ab073f1,
  2025-08-13) the Xbox one is a setting, `SDLJoystickXboxHIDAPI`, on by default off Windows.

## Eden (`eden.toml`)

Repository: <https://git.eden-emu.dev/eden-emu/eden>. Read from source: release tags v0.0.3-rc1 to v0.2.1,
files `src/common/settings_enums.h` and `src/common/settings.h`.

- Enums are stored as the index in `qt-config.ini` under `[Renderer]`: `resolution_setup` and
  `gpu_accuracy` are category Renderer or RendererAdvanced, which `Settings::TranslateCategory` writes
  as `Renderer`.
- The newest range of each key ends at 0.2.2-rc0. Pre-alpha tags are not vouched for.
- Names are the enum's, lower-cased, without `Res`, `_` for `/` (`3_2x` is 3/2x). An aspect name drops
  the `R`.
- A game's `custom/<TITLEID>.ini` (logical `custom.ini`) holds the settings Eden can switch per game, with
  the same enums. The rest only the global file reads.
- A dropped key's first release is found with `git tag --contains` on the commit.

| Row | Fact |
|---|---|
| `resolution_setup` | `Res1_4X` predates v0.0.3-rc1 (v0.0.2-pre-alpha has no 1/4x, indexes differ). bc1d093fe "add 1.25x resolution option (PR 2566)", 2025-10-06, inserted `Res5_4X` before `Res3_2X`: not in v0.0.3, first in v0.0.4-rc1. Index 5 is then 3/2x where it was 2x, and larger indexes move up |
| `gpu_accuracy` | Normal, High, Extreme through v0.0.4-rc3. 9da38715f "Rework GPU Accuracy levels (PR 3129)", 2025-12-09, renamed them Low, Medium, High at the same indexes: first in v0.0.4 |
| `aspect_ratio` | Index of `enum AspectRatio` (R16_9, R4_3, R21_9, R16_10, Stretch), same at v0.0.3-rc1 and v0.2.1 |
| `cpu_debug_mode` [Cpu] | In v0.0.3, not in v0.0.4-rc1. c0fb872d1 (PR 2640), 2025-10-17 |
| `use_fast_cpu_time` [Cpu], `use_fast_gpu_time` [Renderer] | `Paired` toggles beside `fast_*_time` through v0.0.4, gone in v0.1.0-rc1. e4cbcec2f (PR 3233), 2025-12-30. b78089e97 (PR 109) only added the `fast_*_time` settings |
| `shader_backend` [Renderer] | In v0.1.0-rc1, not in v0.1.0. 291b5febe (PR 3313), 2026-01-18, folded it into `renderer_backend` (saved as `backend`) |
| `dump_shaders` [Debugging] | 09b6b3b71 (PR 4018), 2026-06-27 |
| `show_compat` [UIGameList] | 6295d235 (PR 4202), 2026-07-12 |
| `disableControllerApplet` [UI] | a82f31a31 (PR 4498), 2026-09-30, now `controller_applet_mode` |

The last three are global only (`Setting`). No tag held those commits when read, so the first release
without them is written as 0.2.2-rc0.

- SDL (`src/input_common/drivers/sdl_driver.cpp`, every tag to v0.2.1 and master 8bc56280e, 2026-12-22):
  every release reads SDL2. Master moved to SDL3 in ad2e1cc55 "Update to SDL3" (2026-05-18), which v0.2.1
  was cut without, so 0.2.2-rc0 on is taken to read SDL3.
- The hints are those of the default settings: Eden's own Joy-Con driver is on (`enable_joycon_driver`),
  so SDL leaves the Joy-Cons to it. Its Pro Controller driver is off, so SDL opens that pad. SDL's Xbox
  HIDAPI driver is off. On SDL3 Eden also turns on the Steam Controller's.
- Compressed games (`.nsz`, `.xcz`): read from source only, not run. Master 58968bd12 (after v0.2.1) reads
  block-compressed NCZ in its content provider and file system code; v0.2.1 and earlier do not. A solid
  NCZ is not read, which the importer tells from the file. No tag past v0.2.1 on 2026-12-24.
- The Steam bypass of the console applet modes changes the SDL hints as well. Someone who turns it on is
  listed with the default hints, as emukeep does not read that setting.

## EmuDeck (`emudeck.toml`)

Repositories: <https://github.com/dragoonDorise/EmuDeck>, app <https://github.com/EmuDeck/emudeck-electron>.
Read from source: `backend/functions/jsonToBashVars.sh` at d181675 (2026-11-26).

- The app keeps settings in `settings.json`. When it applies them (`jsonToBashVars`, at install and on
  "reconfigure") it copies some into variables of `settings.sh`, which the launcher scripts source. A
  write to the JSON key alone is not seen by launchers until then, so emukeep writes both.
- A key not in the table has no known twin. The pairs hold for every app version.
- `automap.yuzu` is the app's name for the Switch toggle (`autoMapSwitch`), which only Ryubing's launcher
  reads.

## PCSX2 (`pcsx2.toml`)

Repository: <https://github.com/PCSX2/pcsx2>. Read from source at the tag on each side of every change, and
at v2.0.0 and v2.9.226. Settings are in `pcsx2/Pcsx2Config.cpp`, enums in `pcsx2/Config.h`, EE cycle rate
labels in `pcsx2-qt/Settings/EmulationSettingsWidget.ui`.

- Every build is tagged `v<major>.<minor>.<n>`, stable and nightly (EmuDeck installs nightlies).
- The newest range of each key ends at 2.10. A first range starts at the first tag that has the key as
  named: `v1.7.2186` and earlier (renderer kept elsewhere) and 1.7 nightlies before SPU2 output moved to
  `Pcsx2Config.cpp` are not vouched for.
- Keys were compared by value across every v1.7.x and v2.x.y tag by bisection: a change reverted within a
  stretch would not show. 31 tags from v2.1 to v2.9 were also read one by one.
- `gamesettings/<serial>_<crc>.ini` (logical `GameSettings.ini`) holds the same GS and speedhack keys,
  layered over `PCSX2.ini`.

| Row | Source and first tag |
|---|---|
| `Renderer` | `GSOptions::Renderer`, `SettingsWrapIntEnumEx` (`GSSettingIntEnumEx` through v1.7.5815), number of `enum class GSRendererType : s8`. v1.7.2187 (226b0540c, 2022-01-02): Auto -1, DX11 3, Null 11, OGL 12, SW 13 (before that in `pcsx2/GS/GS.h`, other names). v1.7.2208 (81a139b87, 2022-01-08): VK 14. v1.7.2549 (c0628a64a, 2022-03-31): Metal 17. v1.7.2605 (1993203d2, 2022-04-15): DX12 15, unchanged to v2.9.226 |
| `accurate_blending_unit` | number of `enum class AccBlendLevel : u8`: Minimum, Basic, Medium, High, Full, then Ultra (v1.7.2187 to v1.7.2653, 3359b3c7a), Maximum from v1.7.2654 (3b043250b, 2022-04-25), same number. v2.7.180 added a `MaxCount` sentinel, not a level |
| `EECycleRate` | `s8` from -3 to 3 (`MIN_`/`MAX_EE_CYCLE_RATE`). Seven rates listed from v1.7.3624 (eb67c87e2, 2022-11-24), value = `MINIMUM_EE_CYCLE_RATE + index`: 50%, 60%, 75%, 100%, 130%, 180%, 300%, same at v2.0.0 and v2.9.226. v1.7.4700 added a clamp to the range |
| `OutputVolume` to `StandardVolume` | `[SPU2/Output]`: `OutputVolume` first at v1.7.5777 (0f5e7355f, 2024-05-04), through v2.5.219 (b02318e2b). v2.5.220 (ae6e4c98f, 2025-10-12) has `StandardVolume` there, beside the existing `FastForwardVolume` |
| `McdFolderAutoManage` dropped | [EmuCore]: in v2.7.63 (3ae707464), not in v2.7.64 (ac0deff9b, 2026-01-26) |
| `upscale_multiplier` cap | Drop-down lists up to 12x, 25x with `ExtendedUpscalingMultipliers`, and offers at least 10x on any GPU at v2.0.0 (`max(adapter max_upscale_multiplier, 10)`, `GraphicsSettingsWidget.cpp`). At most 10x is written: what more does on a smaller GPU was not read |

SDL (`pcsx2/Input/SDLInputSource.cpp`, `cmake/SearchForStuff.cmake`; v2.0.0, v2.3.197, v2.3.198, master
af128f3b8 = v2.9.258): SDL2 up to v2.3.197, SDL3 from v2.3.198 (ac1a6d334 "Deps: Update to SDL3",
2025-03-02). On Linux all turn on the Wii U Pro and DualShock 3 HIDAPI drivers. Other hints are for Windows
or macOS, or change no pad.

## RetroArch (`retroarch.toml`)

Repository: <https://github.com/libretro/RetroArch>. Read from source: tags v1.19.1, v1.20.0, v1.21.0,
v1.22.2 (`configuration.c`, `gfx/video_defines.h`, `CHANGES.md`).

- Tags are `v<major>.<minor>.<patch>`, the binary says `1.22.2`. No tag lies between v1.20.0 and v1.21.0.
  Every range runs from 1.19.1 to 1.23.
- `retroarch.cfg` and the overrides over it (`<Core>.cfg`, `<Core>/<folder>.cfg`, a game's `<Core>.cfg`)
  read the same keys, so each row is on `*.cfg`.
- `aspect_ratio_index` is the number of `enum aspect_ratio`, same at all four tags. 20 (`config`) and 23
  (`custom`) are the two the menu does not list as a ratio. `_` stands for `:`. `core` is 22, the aspect
  the core reports, and the default.
- v1.21.0 "Turbo fire overhaul" renamed `input_duty_cycle` to `input_turbo_duty_cycle`,
  `input_allow_turbo_dpad` to `input_turbo_allow_dpad` and `input_turbo_default_button` to
  `input_turbo_button`. Neither side reads the other's names. The intent uses the new ones.
- SDL follows the joypad driver, not the version: `input_joypad_driver = "sdl2"` (what EmuDeck writes)
  reads SDL2, `"sdl3"` SDL3, anything else (`udev` by default on Linux) no SDL. A row's `major` is the
  `sdl2` driver's.
- Read at v1.22.2 (`input/drivers_joypad/sdl_joypad.c`) and master faa6301159 (2026-12-22,
  `sdl2_joypad.c`, `sdl3_joypad.c`): v1.22.2 sets no hint that changes a pad (only PS4 rumble). Master
  turns on the HIDAPI Wii driver in both drivers and adds `sdl3` (7f6d624094, 2026-06-24), but still
  says 1.22.2.

## RPCS3 (`rpcs3.toml`)

Repository: <https://github.com/RPCS3/rpcs3>. Only what `import` asks is tabled. A build is
`<release>-<build>-<commit>` (`0.0.42-19759-ffc50905`), where the build counts master commits and alone
orders builds. A boundary is the last commit of the pull request, and its number is the one RPCS3
released it under (`github.com/RPCS3/rpcs3-binaries-linux`, release `build-<commit>`), checked
2026-12-25.

| Ability | Source |
|---|---|
| Boots a decrypted `.iso` | PR 17855 "Full decrypted ISO support", merged 2026-01-09, last commit 49bcc9307 = 0.0.39-18648. Before it an ISO is extracted into a disc folder |
| Boots an encrypted Redump image with `.dkey` or `.key` of its name beside it, or in `<config>/data/redump/` | PR 18498, 110c786d8, 2026-04-10 = 0.0.40-19185. Before it, decrypt with PS3Dec |

## Ryubing (`ryubing.toml`)

Repository: <https://git.ryujinx.app/projects/Ryubing>. Read from source: tags 1.3.3, 1.4.0, Canary-1.4.15,
enums also at 1.3.1, 1.3.2 and every Canary 1.4.1 to 1.4.18
(`src/Ryujinx/Systems/Configuration/ConfigurationFileFormat.cs`, each enum where its type is declared,
`src/Ryujinx.Common/Configuration/Hid/InputBackendType.cs`). The Canary 1.4.15, 1.4.0 and 1.3.3 tarballs
were read for their version text, not run.

- A word key is an enum written by name (`TypedStringEnumConverter` through 1.3.3,
  `JsonStringEnumConverter` from 1.4.0). For an unknown word, through 1.3.3 Ryubing takes the enum's first
  name with a warning. From 1.4.0 the whole file fails to load, is renamed `Config.json.<time>.invalid` and
  defaults load. Input backends have their own converter
  ([research 6](6-ryubing-config-and-emudeck.md)).
- An enum alias is a word too (`SDL2` is `SDL3` from 1.4.0).
- `vsync_mode`, `hide_cursor`, `dram_size` and `multiplayer_mode` are enums stored as numbers in every
  version, so they have no words.
- Every hotkey takes a word of `Configuration/Hid/Key.cs`, same at 1.3.3, 1.4.0, Canary 1.4.15 and 1.4.18,
  so one row `*` covers `hotkeys`. Pad words other than `backend` are not tabled, as a button's depend on
  the device.
- No range goes past 1.4.19. From 1.3.3 and before 1.4.0 is stable 1.3.x. Canary numbers continue stable
  1.4.0's.
- `system_language` lost `Polish` and `Thai` between Canary 1.4.4 and 1.4.5.
- SDL: SDL2 to SDL3 in 1.4.0 (`GamepadSDL3` and its alias `SDL2`). Every release sets the two hints that
  keep each Joy-Con a pad of its own, which is how a pair is told from two pads. The last row has no end.
- Controller id (`input_config[].id`, `player_input_assignments[].devices[].id`): the SDL GUID with CRC
  zeroed, in .NET's layout, after the pad's index. The SDL2 and SDL3 builds differ only in the third group
  of a GUID that holds a name and no vendor. The last row has no end.
- `res_scale` cap: 4, the largest preset (`1..4`, -1 for `res_scale_custom`; `SettingsViewModel.cs`).
