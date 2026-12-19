# How does each emulator set internal resolution, upscale, output size and aspect?

Ticket: [#13](https://github.com/maxenceng/emukeep/issues/13). Researched 2026-12-09.

## Answer

All eight emulators keep internal resolution in a plain config key that emukeep can write, and all eight can override it per game. But the **unit** differs per emulator, so a per-display profile ("Deck 800p", "TV 1080p", "monitor 1440p ultrawide") cannot be one shared number. It has to go through a translation table per emulator, the way EmuDeck's `*_setResolution` functions already do.

| Emulator | Internal resolution key | Unit | "Auto from window" value | Aspect key | Per-game location |
|---|---|---|---|---|---|
| Dolphin | `GFX.ini [Settings] InternalResolution` | int multiplier of 640x528 | `0` (integral multiple of window) | `GFX.ini [Settings] AspectRatio` (int enum) | `GameSettings/<GAMEID>.ini [Video_Settings]` |
| Cemu | none in `settings.xml`. Set by a **graphic pack preset** per title | free-text preset name defined by each pack | none | same graphic packs (ultrawide presets) plus `<FullscreenScaling>` | graphic packs are already per title |
| Eden | `qt-config.ini [Renderer] resolution_setup` | **enum index** (0=1/4x … 3=1x, 4=5/4x, 5=3/2x, 6=2x … 12=8x) | none | `[Renderer] aspect_ratio` (enum index) | `custom/<TITLEID>.ini`, `key\use_global=false` |
| Azahar | `qt-config.ini [Renderer] resolution_factor` | int multiplier of 400x240 (0..18) | `0` | none on desktop: `[Layout] layout_option` (enum) sets the layout; `aspect_ratio` is read by the Android app only | `custom/<TITLEID>.ini`, `key\use_global=false` |
| PCSX2 | `PCSX2.ini [EmuCore/GS] upscale_multiplier` | float multiplier (UI 1..12, 25 with extended) | none | `[EmuCore/GS] AspectRatio` (string) | `gamesettings/<SERIAL>_<CRC>.ini` |
| DuckStation | `settings.ini [GPU] ResolutionScale` | int multiplier (0..32) | `0` | `[Display] AspectRatio` (string, `N:M` allowed) | `gamesettings/<SERIAL>.ini` |
| Ryubing | `Config.json res_scale` (+ `res_scale_custom`) | int 1..4, or `-1` = use float `res_scale_custom` | none | `aspect_ratio` (string enum) | `games/<tid>/Config.json` (full snapshot) |
| RetroArch | **core option** in `<core>.opt` / `<game>.opt`, one name per core | core-specific string vocabulary | depends on core | `retroarch.cfg aspect_ratio_index` (int enum) + core options | `config/<core>/<game>.cfg` and `<game>.opt` (also `<contentdir>.cfg/.opt`) |

What this means for emukeep:

1. **The resolution intent has to be stored as a target ("1080p-equivalent" or "fit window"), then translated per emulator.** Three emulators (Dolphin, Azahar, DuckStation) have an "auto from window size" value (`0`). It makes one config correct for every display, at the cost of losing a fixed performance budget. Dolphin's auto picks an integral multiple of the window, which can land on a much higher scale on a 4K TV.
2. **Encoding is the main write hazard, not the key name.** Eden stores the resolution as an enum **index**, and Eden inserted `Res5_4X` in the middle on 2025-10-06 ([#2566](https://git.eden-emu.dev/eden-emu/eden/commit/bc1d093fe9e5ee4ddee02e3beb43480f5ee2ead9)). Every saved value ≥ 4 changed meaning: the old `5` (2x) became 3/2x. Azahar rewrites numbers as Qt binary `@Variant(...)` blobs. RetroArch's aspect ratio is a positional index (22 = "Core provided"). Cemu preset names are free text that differs per pack. emukeep must map by **label per emulator version**, not store raw numbers.
3. **Invalid values fail silently in three places.** A RetroArch core option value that is not in the core's list is ignored, and the core keeps its default. A Cemu preset name that does not match the pack is ignored (return value dropped). An Eden value that fails to parse falls back to the default, and an out-of-range index is not clamped. `apply` should verify by reading back after a run (see #3 and #5).
4. **None of the internal-resolution keys invalidates a shader cache** (checked in source for all of them). The side effects come from the neighbouring knobs:
   - Dolphin MSAA/SSAA select a different cache file.
   - Eden/Ryubing **docked mode** changes the game's own output (720p handheld vs 1080p docked), so the effective resolution is base × multiplier.
   - In Eden, writing docked=1 while player 1 is a Handheld controller bypasses the GUI guard that switches it to a Pro Controller.
   - PCSX2 auto-applies GameDB fixes only when `upscale_multiplier > 1`.
   - DuckStation's game DB can force `DisableUpscaling`/`DisableWidescreen`.

## Method

- Read the config-schema source at the commits cloned on 2026-12-09 (Cemu `fa7a265`, Dolphin `5ebf34e`, Eden `0ffa960`, Azahar `8e98b4e`, PCSX2 `8173f53`, DuckStation `16436db`, RetroArch `bf38143`, Ryubing `c2c26de`). For history I used the Dec-2024+ partial clones from #5.
- Read the EmuDeck `*_setResolution` functions (EmuDeck `ef32537`, 2026-12-09) as the only existing per-display profile implementation.
- Read the user's current configs read-only (values below). Nothing was modified or run.

Limits: the shader cache claims come from reading which settings feed the cache key or filename, not from running a cache test. RetroArch core option vocabularies were checked only against the user's own `.opt` files, not against each core's source.

## Per emulator

### Dolphin (`GFX.ini`, `Dolphin.ini`)

Source: `Source/Core/Core/Config/GraphicsSettings.cpp`, `MainSettings.cpp`, `VideoCommon/VideoConfig.h`.

- Internal resolution: `GFX.ini [Settings] InternalResolution` int, default `1` (native 640x528). `0` = `EFB_SCALE_AUTO_INTEGRAL` (an integral multiple that fits the window, recomputed on resize, `Present.cpp:360`). Capped by `MaxInternalResolution` (default 12).
- Aspect: `[Settings] AspectRatio` int enum `Auto=0, ForceWide=1, ForceStandard=2, Stretch=3, Custom=4, CustomStretch=5, Raw=6`, plus `CustomAspectRatioWidth/Height`, `Crop`, and `wideScreenHack` bool. Wii games pick 16:9 from the emulated SYSCONF `IPL.AR` (`SYSCONFSettings.cpp`), not from GFX.ini.
- Output/window: `Dolphin.ini [Display] Fullscreen` bool, `RenderToMain` bool, `RenderWindowWidth/Height` int (640x480 default, used when not rendering to main), `RenderWindowAutoSize`, and `FullscreenDisplayRes` = `Auto` or `WxH`. That last one is only used for an XRandR mode switch on X11 (`UICommon/X11Utils.cpp:85`), so it does nothing under Wayland or gamescope. `GFX.ini BorderlessFullscreen`.
- Performance knobs: `MSAA` (u32, written as hex, e.g. `0x00000002`), `SSAA`, `ShaderCompilationMode` (0 Sync, 1 Sync Ubershaders, 2 Async Ubershaders, 3 Async Skip), `WaitForShadersBeforeStarting`, `[Enhancements] MaxAnisotropy`, `[Hacks] EFBScaledCopy`, `[Core] GFXBackend` in Dolphin.ini.
- Per game: user `GameSettings/<GAMEID>.ini`. Section `[Video_Settings]` maps to GFX `[Settings]`, and `[Video_Enhancements]`/`[Video_Hacks]` map the same way (`ConfigLoaders/GameConfigLoader.cpp:112`).
- Side effects: the shader cache filename includes `ShaderHostConfig` bits. These are MSAA, SSAA, per-pixel lighting, stereo, wireframe and others (`ShaderGenCommon.cpp:13-48, 91`). They do **not** include EFB scale. Changing InternalResolution keeps the cache. Toggling MSAA/SSAA switches to a different cache file, so the first run with the new value starts cold. The old file is kept.

### Cemu (`settings.xml`)

Source: `src/config/CemuConfig.cpp`, `src/gui/wxgui/wxCemuConfig.cpp`, `src/Cafe/GraphicPack/GraphicPack2.cpp`.

- Internal resolution: **no global key.** Resolution comes from community graphic packs, one per title. Enabling a pack and choosing its preset is stored in `settings.xml`, for example:
  `<GraphicPack><Entry filename="graphicPacks/downloadedGraphicPacks/BreathOfTheWild/Graphics/rules.txt"><Preset><category>Resolution</category><preset>3440x1440</preset></Preset></Entry></GraphicPack>`.
  The preset is matched by exact `(category, name)` (`GraphicPack2.cpp:716`), and an unmatched name leaves no preset active, with the result ignored (`:143`). Preset names are free text set by each pack: the user's own file has `3440x1440`, `3440x1440 (Ultrawide)`, `3440x1440 (21:9)` and `2560x1440 (2K)` across packs, some with a `category`, some without. Ultrawide aspect also comes from these presets.
- Output/window: `<Graphic><FullscreenScaling>` 0=keep aspect, 1=stretch; `<UpscaleFilter>`/`<DownscaleFilter>` 0=linear, 1=bicubic, 2=bicubic Hermite, 3=nearest; `<VSync>` int; top-level `<fullscreen>` bool, `<window_size><x>/<y>` (-1 = default), `<window_maximized>`. The CLI has `-f/--fullscreen`. Cemu has no output-resolution setting: it renders to the window.
- Performance knobs: `<Graphic><api>` (0 OpenGL, 1 Vulkan), `<AsyncCompile>`, `<vkAccurateBarriers>`, `<GX2DrawdoneSync>`. Per-game `gameProfiles/<titleid>.ini` covers `[Graphics] graphics_api, accurateShaderMul, precompiledShaders` and `[CPU] cpuMode, threadQuantum`. It has no resolution key (`Cafe/GameProfile/GameProfile.cpp:216-268`).
- Side effects: the transferable shader cache is keyed only on the title id (`LatteShaderCache.cpp:300-306, 400-411`), so switching resolution presets does not invalidate it. Packs that replace shaders compile them at boot. Graphic packs are downloaded and updated separately from Cemu, so a pack update can rename presets, and the stored name then silently stops matching.

### Eden (`qt-config.ini`)

Source: `src/common/settings.h`, `settings_enums.h`, `settings_setting.h`, `frontend_common/config.cpp`, `qt_common/config/uisettings.cpp`.

- Internal resolution: `[Renderer] resolution_setup` enum index `Res1_4X=0, Res1_2X=1, Res3_4X=2, Res1X=3 (default), Res5_4X=4, Res3_2X=5, Res2X=6, Res3X=7, Res4X=8 … Res8X=12`. The values are written with `resolution_setup\default=false`. `Res5_4X` was inserted on 2025-10-06 (#2566), which shifted every value ≥ 4 (the old `5` meant 2x and now means 3/2x). Values are parsed with `stoll` and not range-checked, and a parse error falls back to the default (`settings_setting.h:193-214`).
- Docked/handheld: `[System] use_docked_mode` enum `Handheld=0, Docked=1` (default Docked on desktop). The game reads this through `GetOperationMode` (`core/hle/service/am/service/common_state_getter.cpp:189`) and picks its own render size and quality, typically 720p handheld and 1080p docked. The effective internal resolution is therefore the game's choice × `resolution_setup`.
- Aspect/output: `[Renderer] aspect_ratio` `R16_9=0, R4_3=1, R21_9=2, R16_10=3, Stretch=4`; `scaling_filter` (0 Nearest … 6 FSR, 7 Area, … 14 SgsrEdge); `fsr_sharpening_slider` 0..200; `anti_aliasing` 0 None, 1 FXAA, 2 SMAA; `fullscreen_mode` 0 Borderless, 1 Exclusive (Linux default Exclusive); `[UI] fullscreen` bool. Window geometry is a Qt binary blob in `window_state.ini` (`geometry`, `geometryRenderWindow`), migrated out of `qt-config.ini [UI] UILayout\geometry`.
- Performance knobs: `[Renderer] backend` (0 OpenGL GLSL, 1 Vulkan, 2 Null, 3 GLASM, 4 SPIR-V), `gpu_accuracy` (now `Low=0, High=1`), `use_asynchronous_shaders`, `use_disk_shader_cache`, `use_vulkan_driver_pipeline_cache`, `max_anisotropy`, `astc_recompression`, `use_vsync` (0 Immediate, 1 Mailbox, 2 Fifo, 3 FifoRelaxed), `nvdec_emulation`, `dyna_state`.
- Per game: `custom/<TITLEID 16 hex upper>.ini` (`configure_per_game.cpp:87`). A key is active only with `key\use_global=false`. The user's two per-game files contain 93 `use_global=true` lines each and override nothing.
- Side effects: rescaling is applied through a push constant (`RescalingPushConstant`, `vk_graphics_pipeline.h:155`), so `resolution_setup` does not invalidate the pipeline cache. Changing docked mode makes the game take other render paths, which can compile new pipelines on first run, but the cache is not invalidated. The GUI docked toggle disconnects a Handheld player 1 and selects a Pro Controller (`yuzu/main_window.cpp:9631-9638`). Writing `use_docked_mode=1` directly skips that, so emukeep must check `player_0_type` (`ControllerType` 4 = Handheld) whenever it sets docked.

### Azahar (`qt-config.ini`)

Source: `src/common/settings.h`, `src/video_core/renderer_base.cpp`, `src/citra_qt/configuration/config.cpp`, `configure_enhancements.ui`.

- Internal resolution: `[Renderer] resolution_factor` u32, default 1, range 0..18. `0` = auto from window size (`renderer_base.cpp:29-31`), `1` = 400x240, N = N×. The software renderer is always 1×.
- Layout/aspect: `[Layout] layout_option` enum `Default=0, SingleScreen=1, LargeScreen=2, SideScreen=3, SeparateWindows=4 (desktop only), HybridScreen, CustomLayout`. On Android `SeparateWindows` does not exist, so Hybrid/Custom have **different indices on desktop and Android** (`settings.h:44-55`). `aspect_ratio` (0 Default, 1 16:9, 2 4:3, 3 21:9, 4 16:10, 5 Stretch) is read by the Android app only (`android/app/src/main/jni/config.cpp` at 2127.1.1); the Qt desktop config never reads it (`citra_qt/configuration/config.cpp`), and the desktop's layout code treats `Default` as "the only option on desktop" (`core/frontend/framebuffer_layout.cpp`), so a value written there has no effect and a display profile's aspect has nothing to set. Other keys: `swap_screen`, `upright_screen`, `large_screen_proportion` 1..16, `screen_top_stretch`, and the `custom_top_*/custom_bottom_*` pixel rects. `[UI] fullscreen` bool; window geometry is a Qt blob in `[UI] UILayout\geometry`.
- Performance knobs: `graphics_api` (0 Software, 1 OpenGL, 2 Vulkan), `async_shader_compilation`, `use_hw_shader`, `use_disk_shader_cache`, `shaders_accurate_mul`, `use_vsync`, `texture_filter`, `cpu_clock_percentage` 5..400, `frame_limit`.
- Encoding: Azahar writes enums and integers as QDataStream variants, e.g. `resolution_factor=@Variant(\0\0\0\x84\0\0\0\0\0\0\0\x6)` (`config.cpp:257-262`, values promoted to 64-bit). A plain `resolution_factor=6` is accepted on read and rewritten as `@Variant` on save.
- Per game: `custom/<TITLEID>.ini` with `key\use_global=false` (`configure_per_game.cpp:87`). `resolution_factor` and `layout_option` are `SwitchableSetting`s, so they can be set per game (so is `aspect_ratio`, which only Android reads).
- Side effects: `resolution_factor` is not part of the shader disk cache.

### PCSX2 (`inis/PCSX2.ini`)

Source: `pcsx2/Pcsx2Config.cpp` (GSOptions::LoadSave), `pcsx2/GS/GS.cpp`, `pcsx2/VMManager.cpp`, `pcsx2-qt/QtHost.cpp`.

- Internal resolution: `[EmuCore/GS] upscale_multiplier` float, default 1. It is clamped at boot to the GPU's maximum texture size (`GS.cpp:188-201`). The UI lists up to 12×, or 25× with `ExtendedUpscalingMultipliers=true`.
- Aspect: `[EmuCore/GS] AspectRatio` string `Stretch | Auto 4:3/3:2 | 4:3 | 16:9 | 10:7`; `FMVAspectRatioSwitch` (`Off` or the same names); `StretchY`; `CropLeft/Top/Right/Bottom`; `IntegerScaling`. Widescreen is now done through patches (`EnableWideScreenPatches` is deleted from per-game files, `Pcsx2Config.cpp:2151-2155`).
- Output/window: `[UI] StartFullscreen` bool, `[EmuCore/GS] FullscreenMode` string (empty = borderless, else an exclusive mode), `[UI] MainWindowGeometry` base64, `RenderToSeparateWindow`.
- Performance knobs: `Renderer` int (-1 Auto, 12 OpenGL, 13 Software, 14 Vulkan), `accurate_blending_unit`, `texture_preloading`, `MaxAnisotropy`, `TriFilter`, `HWDownloadMode`, `linear_present_mode`, `deinterlace_mode`, `VsyncEnable`.
- Per game: `gamesettings/<SERIAL>_<CRC 8 hex>.ini` with the same sections (`VMManager.cpp:820-830`).
- Side effects: no cache impact (the shader cache is versioned by `SHADER_CACHE_VERSION`, not by settings). Upscaling changes behaviour, though: GameDB upscaling fixes such as half-pixel offset, round sprite and align sprite apply only when `upscale_multiplier > 1` (`GameDatabase.cpp:608-662`, `MaskUpscalingHacks`).

### DuckStation (`settings.ini`)

Source: `src/core/settings.cpp`, `src/core/gpu.h`, `src/core/system.cpp`, `src/core/game_database.cpp`.

- Internal resolution: `[GPU] ResolutionScale` int, default 1, `0` = automatic from window (`settings.cpp:521-522`), max 32 (`gpu.h:34`).
- Aspect: `[Display] AspectRatio` string, `Auto (Game Native)`, `Stretch To Fill`, `PAR 1:1`, or any `N:M` (`ParseDisplayAspectRatio`, `settings.cpp:2126`); `CropMode`, `FineCropMode` + `FineCropLeft/Top/Right/Bottom`, `Scaling` (e.g. `BilinearSmooth`), `Alignment`, `Rotation`; `[GPU] WidescreenHack` bool.
- Output/window: `[Main] StartFullscreen`, `[Main] RenderToSeparateWindow`, `[GPU] FullscreenMode` string (empty = borderless).
- Performance knobs: `[GPU] Renderer` string, `Multisamples`, `PGXPEnable`, `TextureFilter`, `DownsampleMode`, `DitheringMode`; `[Display] VSync`.
- Per game: `gamesettings/<SERIAL>.ini`. Multi-disc games use the first disc's serial (`system.cpp:1489-1495`).
- Side effects: a few VRAM read/extract shaders bake in the resolution scale (`gpu_hw_shadergen.h:68-80`), so a new scale compiles a handful of new variants on first boot. The cache is content-keyed, so nothing is invalidated. Game-database traits `DisableUpscaling`, `DisableWidescreen` and `ForceSoftwareRenderer` (`game_database.cpp:127-149`) override the user's values for listed games.

### Ryubing (`Config.json`)

Source: `src/Ryujinx/Systems/Configuration/ConfigurationFileFormat.cs`, `ConfigurationState.Model.cs`, `UI/ViewModels/SettingsViewModel.cs`, `Program.cs`. JSON keys are snake_case (`JsonHelper.SnakeCaseNamingPolicy`).

- Internal resolution: `res_scale` int `1..4`, or `-1` = use `res_scale_custom` (float) (`SettingsViewModel.cs:726, 843`).
- Docked: `docked_mode` bool. Same game-output effect as Eden.
- Aspect/output: `aspect_ratio` string `Fixed4x3 | Fixed16x9 | Fixed16x10 | Fixed21x9 | Fixed32x9 | Stretched`; `scaling_filter` `Bilinear | Nearest | Fsr | Area`, `scaling_filter_level`; `anti_aliasing` `None | Fxaa | SmaaLow…SmaaUltra`; `start_fullscreen` bool; `window_startup.{window_size_width, window_size_height, window_position_x, window_position_y, window_maximized}`.
- Performance knobs: `graphics_backend` `Vulkan | OpenGl`, `backend_threading`, `max_anisotropy` float, `enable_shader_cache`, `enable_texture_recompression`, `vsync_mode`.
- Per game: `games/<tid>/Config.json` is a **full copy** loaded instead of the global file (#6). An intent change to `res_scale` must be written into every per-game copy, or `apply` leaves those games on the old value.
- Side effects: no scale reference in `Ryujinx.Graphics.Gpu/Shader/DiskCache`, so `res_scale` does not invalidate the shader cache.

### RetroArch (`retroarch.cfg`, core options)

Source: `configuration.c`, `gfx/video_defines.h`, `core_option_manager.c`.

- Internal resolution is **not a RetroArch key**. It is a core option, one name per core. From the user's own `.opt` files: `beetle_psx_hw_internal_resolution = "2x"`, `duckstation_GPU.ResolutionScale = "3"` (SwanStation), `reicast_internal_resolution = "1920x1440"` (Flycast), `mupen64plus-43screensize = "1280x960"` / `mupen64plus-169screensize` / `mupen64plus-parallel-rdp-upscaling = "1x"`, `melonds_opengl_resolution`. The last one shows the hazard: the same key holds `"5x native (1280x960)"` in `melonDS.opt` and `"5"` in `melonDS DS.opt` because the two cores use different vocabularies. A value not in the core's list is ignored and the core keeps its default (`core_option_manager.c:1143-1161`).
- Aspect/output (`retroarch.cfg`, overridable): `aspect_ratio_index` is a positional enum (`video_defines.h:46-75`: 0=4:3, 1=16:9 … 20=Config, 21=Square pixel, 22=Core provided, 23=Custom, 24=Full); also `video_aspect_ratio_auto`, `video_aspect_ratio` (float), `custom_viewport_width/height`, `video_scale_integer` (+ `_overscale`, `_axis`), `video_crop_overscan`, `video_fullscreen`, `video_windowed_fullscreen`, `video_fullscreen_x/y` (0 = desktop), `video_scale` (window multiplier), `video_window_custom_size_enable`, `video_windowed_position_width/height`. Many cores add their own aspect/widescreen options.
- Performance knobs: `video_driver`, `video_threaded`, `video_max_swapchain_images`, `video_hard_sync`, `run_ahead_*`, `video_shader_enable` plus shader presets (`<core>/<core|dir|game>.slangp`), which are tied to output resolution for CRT shaders.
- Per game: overrides `config/<core>/<game>.cfg`, `<contentdir>.cfg`, `<core>.cfg` (diff-only against the main config). Core options go in `<core>/<core>.opt`, `<contentdir>.opt` or `<game>.opt` when `global_core_options = false` (the user's setting), otherwise in `retroarch-core-options.cfg`.
- Side effects: none at RetroArch level. Some core resolution options apply only after a core restart. Core-level caches belong to the core (e.g. the Dolphin or Flycast core).

## EmuDeck's existing per-display mapping

EmuDeck writes resolution at install or reset from one choice per emulator (`720P/1080P/1440P/4K`). If `4K` is chosen on a screen narrower than 3840, it falls back to a lower value (`functions/EmuScripts/emuDeck*.sh`, `*_setResolution`):

| Choice | Dolphin `InternalResolution` | PCSX2 `upscale_multiplier` | DuckStation `ResolutionScale` | Azahar `resolution_factor` | Eden `resolution_setup` / `use_docked_mode` | Ryubing `res_scale` / `docked_mode` | Cemu |
|---|---|---|---|---|---|---|---|
| 720P | 2 | 2 | 3 | 3 | 3 (1x) / 0 | 1 / false | `NYI` |
| 1080P | 3 | 3 | 5 | 5 | 3 (1x) / 1 | 1 / true | `NYI` |
| 1440P | 4 | 4 | 6 | 6 | 6 (2x) / 0 | 2 / false | `NYI` |
| 4K | 6 | 6 | 9 | 9 | 6 (2x) / 1 | 2 / true | `NYI` |

Problems in that code:

- **Eden's 4K fallback writes `multiplier=2` (Res3_4X, 0.75x) and `docked="true"`.** `true` does not parse as an integer, so Eden falls back to the default (Docked on desktop). It is right by accident, but the 0.75x looks like a bug. The intent was probably `3` (1x).
- **The Azahar `sed '/resolution_factor=/c…'` also matches `screenshot_resolution_factor=`.** The user's file has a stray `resolution_factor=6` in `[UI]` as a result.
- **Cemu has no implementation.**

emukeep's per-display profile replaces exactly this table. It should own the table per emulator version, instead of relying on raw numbers.

## User's current values (read-only snapshot)

| Emulator | Internal resolution | Aspect / output | Other |
|---|---|---|---|
| Dolphin (Flatpak) | `InternalResolution = 3` (EmuDeck says 1440P, which would be 4) | `AspectRatio = 0`; per-game `AspectRatio = 3` (Stretch) in GM4E01, GMSE01, GZ2E01; `Fullscreen = True`, `RenderToMain = True` | `MSAA = 0x00000002`, `ShaderCompilationMode = 2`, `WaitForShadersBeforeStarting = True`, Vulkan |
| Cemu | packs: BotW `3440x1440`, DKC:TF / SM3DW `3440x1440 (Ultrawide)`, WWHD `3440x1440 (21:9)`, Rayman Legends `2560x1440 (2K)`, Bayonetta `2560x1440`, … | `FullscreenScaling 0`, `fullscreen false` | `api 1` (Vulkan), `AsyncCompile true` |
| Eden (Flatpak) | `resolution_setup=6` (2x, `\default=false`) | `use_docked_mode=1`, `aspect_ratio=0`, `scaling_filter=7` (Area), `fullscreen_mode=1`, `[UI] fullscreen=true` | `backend=1`, `gpu_accuracy=1`, async shaders on, `player_0_type=0` (Pro) |
| Azahar | `resolution_factor=@Variant(…\x6)` (6×) | `layout_option=@Variant(…\x5)` (Hybrid on desktop), `fullscreen=true` | Vulkan, async shaders on |
| PCSX2 | `upscale_multiplier = 4` | `AspectRatio = Auto 4:3/3:2`, `StartFullscreen = true` | `Renderer = 14` (Vulkan), `accurate_blending_unit = 1`, `MaxAnisotropy = 16`; 2 per-game files |
| DuckStation | `ResolutionScale = 6` | `AspectRatio = Auto (Game Native)`, `CropMode = Overscan`, `StartFullscreen = true` | Vulkan, PGXP on |
| Ryubing | not installed | | |
| RetroArch (Flatpak) | per-core `.opt` (see above) | `aspect_ratio_index = 22` (Core provided), `video_fullscreen = true`, `video_windowed_fullscreen = true`, `custom_viewport 956x717` | Vulkan, `config_save_on_exit = false`, `global_core_options = false`, `game_specific_options = true` |

Several of these were tuned for a 3440x1440 ultrawide (Cemu presets, Dolphin/PCSX2/DuckStation at 3–6×). On a Deck panel (1280x800) the same values cost performance with no visible gain. That is the case the per-display profile exists for.
