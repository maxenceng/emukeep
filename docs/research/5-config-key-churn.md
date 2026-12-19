# Do emulator updates actually rewrite config keys?

Ticket: [#5](https://github.com/maxenceng/emukeep/issues/5). Researched 2026-12-09.

## Answer

Yes. Every emulator studied renamed, dropped or reset at least one user-visible config key between Dec 2024 and Dec 2026. Most did so without carrying the old value over. The rate varies a lot:

| Emulator | Window | Renamed / dropped / reset (user-visible) | Carries the old value over? | Reaches a typical Deck user? |
|---|---|---|---|---|
| **Eden** | Apr 2025 to now (repo starts 2025-04) | ~10 events | Almost never. Enums are stored as integers, so a reorder silently changes meaning | Yes: frequent releases (v0.0.3 to v0.2.1 in 2025-11 to 2026-06) |
| **DuckStation** | Dec 2024 to now | 6 events | None of the 6 read the old key | Yes: rolling releases |
| **Ryubing** | Oct 2024 to now | 6 schema changes to existing keys, 3 of them resets | Yes, through a versioned migrator, but some steps overwrite the user's value | Yes |
| **Dolphin** | Dec 2024 to now | 4 keys dropped | No (removed features) | Yes: release every ~3 months |
| **PCSX2** | Dec 2024 to now | 2 relevant keys (plus debugger UI keys) | No | Yes |
| **RetroArch** | Dec 2024 to now | 3 turbo keys renamed in one PR, plus ~10 minor drops (not dated) | No | Yes |
| **Azahar** | Dec 2024 to now | 1 desktop rename, plus Android-only renames and a one-time data-dir migration | Data dir: yes. Keys: no | Yes |
| **Cemu** | Dec 2024 to now | 1 rename (fixed with a fallback 2.5 months later), 1 dropped legacy migration | Fallback added later | **No.** No release since v2.6 (2025-02-06), and Flathub still builds v2.6, so stable users have seen zero changes |

So `check-update` targets a real problem that keeps coming back, but not an evenly spread one. It matters most for **Eden**, then **DuckStation** and **Ryubing**. It matters least for **Cemu**, which has shipped nothing in 22 months.

Two failure modes are more dangerous than a plain rename, because the key name stays the same while the meaning changes:

- **Eden integer enums**: the stored number keeps its key, but the label it maps to changes.
- **Ryubing downgrades**: a config written by a newer build makes an older build discard the whole file.

A check that only diffs key names misses both, so `check-update` must also compare values.

## Method

- Partial clones (`--filter=blob:none`, history since 2024-10) of Cemu, Dolphin, PCSX2, DuckStation, Azahar and RetroArch from GitHub, Eden from git.eden-emu.dev and Ryubing from git.ryujinx.app. Nothing from the clones was executed.
- For each emulator, I pulled the config-key names out of the schema source (`CemuConfig.cpp`, `Source/Core/Core/Config/*.cpp`, `src/common/settings.h`, `src/core/settings.cpp`, `pcsx2/Pcsx2Config.cpp`, `configuration.c`) at the last commit before 2024-12-09 and at HEAD. I diffed the two sets, then read the removing commit for each dropped key to classify it as a rename, a drop or a reset.
- Ryubing has an explicit versioned migrator (`ConfigurationState.Migration.cs`), so I read each step directly.
- I counted only keys a user can set. I excluded pure additions, and keys that only moved between source files but are still read from the same config file. For example, Cemu's GUI keys moved to `wxCemuConfig.cpp` in July 2025 and still live in `settings.xml`.

Limits:

- The regex extraction can miss keys defined through unusual macros. RetroArch's later drops are listed but not dated.
- Value-level changes were found by reading commits, not exhaustively. Default-value changes are noted but not counted.

## Findings by emulator

### Eden (Switch, yuzu lineage): the highest rate of changes

Eden writes each value plus a `key\default=true|false` flag ([frontend_common/config.cpp](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/frontend_common/config.cpp)). Enums are serialized as their integer value (`ToString` → `std::to_string(underlying_type(value))` in `src/common/settings_setting.h`).

- 2025-04-04: `enable_telemetry` removed (telemetry stripped).
- 2025-05-29: `use_fast_gpu_time` replaced by `fast_gpu_time` ([#109](https://git.eden-emu.dev/eden-emu/eden/commit/b78089e978331c113a0fcf0ce9e71f592d52a242)). Read again against the tags for the Eden adapter: #109 added `fast_gpu_time` beside the old toggle, which v0.0.3-rc1 to v0.0.4 still hold and v0.1.0-rc1 (with #3233) no longer does.
- 2025-07-01: `yuzu_username` / `yuzu_token` replaced by `eden_username` ([94c66f98](https://git.eden-emu.dev/eden-emu/eden/commit/94c66f98bfa69f71f5d0623cecac8444e383d34d)).
- 2025-10-17: `cpu_debug_mode` bool replaced by a new `CpuAccuracy::Debugging` enum value ([#2640](https://git.eden-emu.dev/eden-emu/eden/commit/c0fb872d1a63bacca6cfc5528de140fa363191ba)).
- 2025-12-09: `ENUM(GpuAccuracy, Normal, High, Extreme)` became `ENUM(GpuAccuracy, Low, Medium, High)` ([#3129](https://git.eden-emu.dev/eden-emu/eden/commit/9da38715fe3e84794e8f583d7706b72d13dfe2ce)). Because the value is stored as an integer, a saved `gpu_accuracy=1` (was "High") now means "Medium", and `2` (was "Extreme") now means "High". The key name did not change. This PR also removed the Early Release Fences toggle.
- 2025-12-30: "Reorganize graphics/CPU settings, saner defaults" ([#3233](https://git.eden-emu.dev/eden-emu/eden/commit/e4cbcec2f10b1d03626eb0c79971eb6272fd6e87)) removed `use_fast_cpu_time` and changed defaults, for example CPU clock Boost became Off. Users whose key carries `\default=true` silently pick up the new default.
- 2026-01-18: `shader_backend` was merged into `renderer_backend` (`OpenGL_GLSL, Vulkan, Null, OpenGL_GLASM, OpenGL_SPIRV`) ([#3313](https://git.eden-emu.dev/eden-emu/eden/commit/291b5febecdee943a630aaa884f25c5d4d6688d1)). A user who had chosen GLASM or SPIR-V falls back to GLSL.
- 2026-06-14: "fix various crashes due to invalid/corrupted/outdated settings", which mentions "lots of 'out of index' errors" ([#4070](https://git.eden-emu.dev/eden-emu/eden/commit/60e10327715e420f652ed148e72e22ce8ded55a3)). This is direct evidence that stale configs broke real users.
- 2026-06-27: `dump_shaders` split into new GPU-logging keys ([#4018](https://git.eden-emu.dev/eden-emu/eden/commit/09b6b3b71e74a47ae8b8ffe64b1803fc34bae6a2)).
- 2026-07-12: `show_compat` removed ([#4202](https://git.eden-emu.dev/eden-emu/eden/commit/6295d235818c69f9466e282e099f6f588d13d9d9)).
- 2026-09-30: `disableControllerApplet` bool merged into `controller_applet_mode` = HLE/LLE/Disabled ([#4498](https://git.eden-emu.dev/eden-emu/eden/commit/a82f31a310c5dc7cae50c47b3306510a24cc36a6)).
- Also changed: `settings_enums.h` was touched 30+ times in 20 months, mostly by appending values. Appending is safe for integer storage; reordering, as in #3129, is not.

### DuckStation: six renames, none migrated

Each change below replaced the old key's read and write outright in `src/core/settings.cpp`. None reads the old key as a fallback.

- 2025-02-02: `Display/StretchVertically` dropped ([64d3716c](https://github.com/stenzek/duckstation/commit/64d3716cfdd3d85f5798348650dafdd47e4a43cc)).
- 2025-03-07: `GPU/PGXPDepthClearThreshold` renamed to `GPU/PGXPDepthThreshold` ([2bfbec3e](https://github.com/stenzek/duckstation/commit/2bfbec3e9ebae14a7d934aa80ebb49c031ea7e93)).
- 2025-03-22: `GPU/TrueColor`, `ScaledDithering` and `AccurateBlending` (3 bools) replaced by the `GPU/DitheringMode` string ([2311c8d2](https://github.com/stenzek/duckstation/commit/2311c8d287785b07e51a04216ca2f7771f8d1e72)).
- 2025-09-28: `Display/CustomAspectRatioNumerator` and `CustomAspectRatioDenominator` folded into `Display/AspectRatio` ([6c1ee0ca](https://github.com/stenzek/duckstation/commit/6c1ee0ca875d01d18e794a8173dad17f368c15f6)).
- 2026-11-01: `Console/Enable8MBRAM` bool replaced by `CPU/RAMSize` = Default/4MB/8MB/16MB ([37f37822](https://github.com/stenzek/duckstation/commit/37f378220bb4d45d06aac4fc45eb068d44281b8d)). Both the section and the type changed.
- 2026-11-07: `Hacks/DMAMaxSliceTicks`, `DMAHaltTicks` and `GPUMaxRunAhead` renamed to `...Cycles` / `GPUMaxRunAheadCycles` ([4360c2c6](https://github.com/stenzek/duckstation/commit/4360c2c673b863e2971c683a39d93c0a61a5105f)).

### Ryubing (Switch): a versioned migrator that sometimes resets values

`ConfigurationFileFormat.CurrentVersion` went from 51 to 73, with 22 bumps since 2024-10. Most bumps only add a key with a default. The ones that touch existing user values:

- 2024-10-21, v54: `ExpandRam` (bool) replaced by `DramSize`. The migration sets `DramSize = 4GiB` regardless of the old `ExpandRam`, so the user's value is **reset** ([f76a97c](https://git.ryujinx.app/ryubing/ryujinx/-/commit/f76a97c976d2de996b3941791e2ea16e25a57d69)).
- 2024-11-25, v57: `EnableVsync` replaced by `VSyncMode`. The migration sets `VSyncMode = Switch` unconditionally, which is a **reset**. `EnableVsync` is kept only "for file format compatibility" ([2e6794e](https://git.ryujinx.app/ryubing/ryujinx/-/commit/2e6794e69b33405990aff15e7dbe5a0f589666bf)).
- 2024-12-29, v59: `IgnoreApplet` forced to false. The comment says it was "accidentally enabled by default… users who want to use it will simply need to re-enable it once after updating". This is a deliberate **reset** ([f362bef](https://git.ryujinx.app/ryubing/ryujinx/-/commit/f362bef43d3460fdd8eaf2fbd023588bee969cd6)).
- 2025-02-10, v65: `CheckUpdatesOnStart` replaced by `UpdateCheckerType`, with the value carried over ([fe9fe2a](https://git.ryujinx.app/ryubing/ryujinx/-/commit/fe9fe2a10f6e9664823c5bfdb50a9b7224b17c87)).
- 2025-02-13, v67: `DisableInputWhenOutOfFocus` replaced by `FocusLostActionType`, with the value carried over ([17e8ae1](https://git.ryujinx.app/ryubing/ryujinx/-/commit/17e8ae1d9ae8696203fedc2fa86bad0760485b69)).
- 2025-11-07, v71: `AudioBackend` value `SDL2` mapped to `SDL3`, carried over ([ed89ffd](https://git.ryujinx.app/ryubing/ryujinx/-/commit/ed89ffd3f80cd8221697bd97b0fb675d91135c22)).
- **Downgrades**: in `ConfigurationState.Migration.cs`, if `cff.Version > CurrentVersion` the loader logs "Unsupported configuration version … loading default". Rolling back to an older build after a config bump therefore discards the whole config. `check-update` should guard against this as well as against upgrades.

### Dolphin: four drops, all features removed

- 2025-01-05: `GFX/Settings/UseFFV1` dropped when the FFV1 codec was replaced by Ut Video ([PR #13233](https://github.com/dolphin-emu/dolphin/pull/13233)).
- 2025-03-14: `Core/AudioStretch` and `AudioStretchMaxLatency` dropped. They were replaced by the new `AudioBufferSize`, `AudioFillGaps` and `AudioPreservePitch` keys, with no mapping ([PR #13352](https://github.com/dolphin-emu/dolphin/pull/13352), Granule Synthesis).
- 2026-04-02: `GBA/Threads` dropped; GBAs now always run threaded ([26583fd0](https://github.com/dolphin-emu/dolphin/commit/26583fd026b4a236de332827bbf4fd91ffb18dcf)).
- 2026-11-11: `Core/BBDumpPort` dropped ([b4c90227](https://github.com/dolphin-emu/dolphin/commit/b4c90227c1f1035366f003d017327185979c2346)). This is in dev builds only so far.
- In the same window 86 keys were added, which shows that most Dolphin churn is additive.

### PCSX2

- 2025-03-12: debugger window keys (`FontWidth`, `FontHeight`, `ShowDebuggerOnStart`, …) dropped ([92baf775](https://github.com/PCSX2/pcsx2/commit/92baf77509e7c999257a268098503cbc5eee0a2e)). This has low impact.
- 2025-10-12: `SPU2/Output/OutputVolume` renamed to `StandardVolume`, with no fallback, so a custom volume returns to 100 % ([ae6e4c98](https://github.com/PCSX2/pcsx2/commit/ae6e4c98f6b60f87a5899d589494314ea4844952)).
- 2026-01-26: `McdFolderAutoManage` dropped ([ac0deff9](https://github.com/PCSX2/pcsx2/commit/ac0deff9b24f84d0a0f385cf02e7ad4ef67cb214)).

### RetroArch

- 2025-02-28, Turbo Fire overhaul ([PR #17633](https://github.com/libretro/RetroArch/pull/17633)): three keys renamed with no fallback:
  - `input_duty_cycle` became `input_turbo_duty_cycle`.
  - `input_allow_turbo_dpad` became `input_turbo_allow_dpad`.
  - `input_turbo_default_button` became `input_turbo_button`.
- Other keys missing from HEAD source, not dated: `audio_block_frames`, `check_firmware_before_loading`, `frame_time_counter_reset_after_*`, `menu_show_help`, `menu_show_legacy_thumbnail_updater`, `video_hdr_enable`, `video_hdr_display_contrast`.
- RetroArch rewrites `retroarch.cfg` on exit, so unknown keys disappear on the next save.

### Azahar (3DS)

- 2025-03-09: one-time data and config migration prompt from Citra or Lime3DS directories ([ac7671e](https://github.com/azahar-emu/azahar/commit/ac7671e24733dd3325b0e3b2945a9dff50c1b0dc)).
- 2025-04-23: `turbo_speed` renamed to `turbo_limit` on desktop and Android ([975ad17](https://github.com/azahar-emu/azahar/commit/975ad174427cfb5760fd7a0385269728e28ac5ca)). No desktop release ever had `turbo_speed`: the rename came before 2121-rc1, and the 2120 tags hold neither name.
- 2025-09-10: Android-only renames of the performance-overlay keys ([72c924a](https://github.com/azahar-emu/azahar/commit/72c924a4568c264c845fa6ad5921df38e5fab5a0)).
- 2026-11-05: Android-only move of input settings into the INI ([e75e4c6](https://github.com/azahar-emu/azahar/commit/e75e4c63a110eca2740824378537e434d7be43ae)).

### Cemu: churn in source, none in releases

- 2025-12-06: the Metal backend PR renamed `Graphic/device` to `Graphic/vkDevice`, which reset the user's GPU choice ([PR #1287](https://github.com/cemu-project/Cemu/commit/26e40a4bce13ff75b4e07fd388ccb05fc3bbbcf5)).
  - 2026-02-20: fixed by reading the legacy key as a fallback ([4ca4d1c](https://github.com/cemu-project/Cemu/commit/4ca4d1caedf799599aab4227be5507dba0942730)). The fix's comment says: "backwards compatibility with settings from 2.6 and before (renamed to "vkDevice")".
- 2026-05-08: migration from SDL2 to SDL3 ([f3fecba](https://github.com/cemu-project/Cemu/commit/f3fecba313f146d5cf822491f0b3786ad606fceb)). Controller GUID handling moved to `SDL_GUID`. This is relevant to `pads` and to the CRC complaint in [Cemu #1524](https://github.com/cemu-project/Cemu/issues/1524), not to key names.
- 2026-11-10: the Cemu 1.x `.txt` to `.xml` controller-profile migration was removed ([2c60920](https://github.com/cemu-project/Cemu/commit/2c6092097cb44d8266a0a58b6512dfb8122bf7b1)).
- **The last release is v2.6 (2025-02-06)** ([releases](https://github.com/cemu-project/Cemu/releases)), and the Flathub manifest `info.cemu.Cemu.yml` still pins `tag: v2.6`. Users on stable AppImage or Flatpak have had no config churn since Feb 2025. The day a v2.7 ships, it will bundle 22 months of changes, including the SDL3 GUID change, in a single update.

## What this means for emukeep

1. **`check-update` is justified, but sized to a few events a year per emulator.** It is not a constant problem. Across the 8 emulators there are roughly 35 user-visible key changes in two years. Only about 4 of them carry the old value over (Ryubing's migrator ×3, Cemu's late fallback); the rest drop or reset it. Few users report this (n238 found 4 reports), which fits silent resets of low-traffic keys: the user just finds a setting "back to default".
2. **Priority order:** Eden > DuckStation > Ryubing > Dolphin ≈ PCSX2 ≈ RetroArch > Azahar > Cemu (latent: a large batch is waiting for its next release).
3. **Comparing key names alone is not enough.** The checker must also compare *values* and detect type or enum changes:
   - Eden enum reorder (#3129, #3313).
   - Ryubing migrator resets (v54, v57, v59).
   - DuckStation bool → enum changes (DitheringMode, RAMSize).
4. **A cheaper design may be enough:** since `apply` already owns an intent file, `check-update` reduces to the following steps:
   1. Run the new build against a scratch copy (headless or with a short timeout) and let it save the config.
   2. Re-read every intent key from the saved file.
   3. Report each intent key that is missing or whose value differs.

   This catches renames, drops and resets with no per-emulator rename table. A table of known renames, like the lists above, can add hints such as "`OutputVolume` → `StandardVolume`".
5. **Guard downgrades too.** Ryubing loads defaults for configs from newer versions. Any rollback path in emukeep should restore the pre-update config backup rather than let the older build read the newer file.
6. **Default-flag semantics.** Eden's `\default=true` means that an intent value equal to today's default must be written with `\default=false`. Otherwise a future default change silently overrides it, as happened with #3233.
