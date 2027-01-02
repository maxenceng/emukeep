# Binding schema per emulator, per controller type and per game

Ticket: [#19](https://github.com/maxenceng/emukeep/issues/19). Researched 2026-12-09.

Sources were read on the default branch on 2026-12-09: Dolphin `5ebf34ea80`, Cemu `fa7a265e03`,
PCSX2 `8173f53ecc`, DuckStation `16436dbc85`, RetroArch `bf38143786`, Azahar `92a91c5e62`,
SDL `26e7e7a63b`, Eden `40895a4a1e` (git.eden-emu.dev), Ryubing `master` (git.ryujinx.app;
see also [#6](6-ryubing-config-and-emudeck.md)). File paths below are repo paths at those commits.

## Answer

All 8 store bindings in their own format, but 7 of them describe a physical button in terms of
SDL's **gamepad** abstraction, either by name or by `SDL_GamepadButton` index. That abstraction
is positional: south, east, west and north face buttons, d-pad, shoulders, trigger axes, stick
clicks, back/start/guide, misc1, paddles 1-4 and touchpad. A neutral vocabulary made of those
SDL3 element names can therefore be mapped to every emulator, with four exceptions that need
extra rules:

1. **Eden** stores **raw SDL joystick** indices (`button:N`, `hat:0,direction:up`, `axis:N`), not
   gamepad indices. Translating needs the device's SDL gamepad mapping, which differs per pad
   and per SDL version. For example, a DS4's d-pad is `hat:0` in Eden but buttons 11-14 in
   Azahar.
2. **Azahar** stores raw joystick indices with `api:joystick` (the default), or SDL2
   GameController indices with `api:controller`. emukeep can always write `api:controller`.
   This is the only case where the translation is a fixed table.
3. **Ryubing**'s face-button names are **labels, not positions**. `"button_a": "B"` means "the
   pad button labelled B or Circle", resolved per pad with `SDL_GetGamepadButtonLabel`. The same
   file therefore gives a different physical layout on a Switch Pro pad than on an Xbox or DS4
   pad.
4. **RetroArch** has two layers. Autoconfig files map physical to RetroPad, per device and per
   driver (`udev` = evdev indices, `sdl2` = SDL2 GameController indices). Remaps then map
   RetroPad to RetroPad, which is device-independent. emukeep should write remaps and player
   binds against RetroPad ids, and leave autoconfig alone.

A neutral layout is therefore a map from *emulated control* (GC `A`, Switch `ZL`, PS2 `Cross`,
Wii `IR/Up`, and so on) to a *neutral physical element*, plus a small set of non-button
targets (stick axes, motion, pointer). Every adapter then renders that element into its own
syntax.

Per-game selection exists in 7 of 8, and in every one of them it works **by naming a whole
profile**. None of them uses per-button overrides. **Azahar has no per-game input at all.**

## 1. Per-emulator schema

| Emulator | Where bindings live | Binding syntax (one button) | Device identity in the binding | SDL |
|---|---|---|---|---|
| **Dolphin** | `Config/GCPadNew.ini` `[GCPad1-4]`, `WiimoteNew.ini` `[Wiimote1-4]`, `Hotkeys.ini`; profiles `Config/Profiles/{GCPad,Wiimote,...}/<name>.ini` section `[Profile]` | Expression language: `` `Button S` ``, `` `Shoulder L` ``, `` `Trigger L` ``, `` `Left X+` ``, `Pad N`, combos `@(`Back`+`Start`)`, `&`, `\|`, `!` | `Device = SDL/<n>/<SDL gamepad name>` per section (name only, no GUID) | SDL3 |
| **Cemu** | `controllerProfiles/controller0-3.xml`, named profiles `controllerProfiles/<name>.xml` | `<entry><mapping>VPAD id</mapping><button>code</button></entry>`. code 0-31 = `SDL_GamepadButton` index, 32/33 ZL/ZR, 34-37 d-pad, 38-47 axis/rotation/trigger ± | `<api>SDLController</api><uuid><n>_<SDL GUID hex></uuid>` | SDL3 on main (user's build: 2.30.3) |
| **Eden** | `qt-config.ini` `[Controls]` `player_N_button_a=...`; profiles `input/<name>.ini` (keys without `player_N_`); a game's `custom/<titleid>.ini` holds its own `player_N_*` bindings, without `use_global` lines | Param pack: `"engine:sdl,port:0,guid:<g>,button:1"`, `hat:0,direction:up`, `axis:4,threshold:0.5,invert:+` | `guid:` = SDL GUID with CRC bytes 2-3 zeroed, plus `port:` | SDL3, **raw joystick indices** |
| **Azahar** | `qt-config.ini` `[Controls]` `profiles\N\button_a=...`, `profile=` index, `profiles\N\name` | Param pack: `"button:1,engine:sdl,guid:<g>,port:0"`, optional `api:controller` | `guid:` full SDL2 GUID + `port:`; `maptype` = guid+port / guid / all | SDL2 |
| **PCSX2** | `inis/PCSX2.ini` `[Pad1..8]`, `[Hotkeys]`; profiles `inputprofiles/<name>.ini` | `Cross = SDL-0/FaceSouth`, `L2 = SDL-0/+LeftTrigger`, `LUp = SDL-0/-LeftY`, combos `SDL-0/Back & SDL-0/Start` | `SDL-<player index>` only | SDL3 |
| **DuckStation** | `settings.ini` `[Pad1..8]`, `[Hotkeys]`; profiles `inputprofiles/<name>.ini` | `Cross = SDL-0/A` (south), `SDL-0/DPadUp`, `SDL-0/+LeftTrigger`; same combo syntax | `SDL-<player index>` only | SDL3 |
| **RetroArch** | Physical to RetroPad: `autoconfig/<driver>/<pad>.cfg` (`input_a_btn = "1"`, `input_l2_axis = "+4"`, `h0up`); user binds in `retroarch.cfg` `input_player1_a_btn`; logical remaps in `config/remaps/<core>/...rmp` (`input_player1_btn_a = "8"`) | Driver-specific indices (autoconfig and player binds); RetroPad ids in remaps | Autoconfig matched by `input_vendor_id`/`input_product_id` (+30), `input_device` name (+20), `input_phys` (±10), `_altN` alternates; ports by `input_player1_joypad_index`, optional `input_player1_reserved_device` | `udev` (Flatpak default) or `sdl2` |
| **Ryubing** | `Config.json` `input_config[]` (+ `player_input_assignments[]`); profiles `profiles/controller/<name>.json` | `"right_joycon": {"button_a": "B", ...}`, values from `GamepadButtonInputId` (`A B X Y LeftStick RightStick LeftShoulder RightShoulder LeftTrigger RightTrigger DpadUp.. Minus Plus Guide Misc1 Paddle1-4 Touchpad`) | `id: "<n>-<SDL3 GUID, CRC zeroed, .NET layout>"` (see #6) | SDL3, **label-based faces** |

Evidence:

- Dolphin names: `Source/Core/InputCommon/ControllerInterface/SDL/SDLGamepad.h`
  `s_sdl_button_names` (`"Button S"` … `"Misc 6"`) and `s_sdl_axis_names`. The device name is
  `SDL_GetGamepadName` (`SDLGamepad.cpp` ctor). `Button::IsMatchingName` also accepts the legacy
  Xbox names `Button A/B/X/Y` *positionally*, plus the old `Button 0` raw names.
- Cemu: `src/input/InputManager.cpp` `load()` reads `<type>`, `<controller><api><uuid><display_name>`
  and `<mappings><entry>`. `src/input/api/Controller.h` `Buttons2` (kButton0-31, ZL/ZR, d-pad,
  `kAxisXP`=38 … `kRotationYN`=47). The uuid is `"{guid_index}_" + SDL_GUIDToString` in
  `src/input/api/SDL/SDLController.cpp`. VPAD mapping ids are in `src/input/emulated/VPADController.h`.
  Each emulated type (`Wii U GamePad`, `Wii U Pro Controller`, `Wii U Classic Controller`,
  `Wiimote`) has its own mapping-id enum.
- Eden: `src/input_common/drivers/sdl_driver.cpp` `GetGUID` zeroes bytes 2-3.
  `GetDefaultButtonBinding` maps Switch `A`→`SDL_GAMEPAD_BUTTON_EAST`, `B`→`SOUTH`, `X`→`NORTH`,
  `Y`→`WEST`. `BuildParamPackageForBinding` writes `binding.input.button/hat/axis`, which is the
  **joystick-side** index behind the gamepad mapping. Profile path:
  `src/yuzu/configuration/input_profiles.cpp` (`ConfigDir/input/<name>.ini`).
- Azahar: `src/input_common/sdl/sdl_impl.cpp` `SDLButtonFactory::Create` (params `api`,
  `guid`, `port`, `maptype`, `button|hat|axis`). Polling writes `api=controller` for
  `SDL_CONTROLLER*` events and `api=joystick` otherwise. `maptype=all` with `api=controller`
  ignores the GUID entirely. `src/common/settings.h` `enum class InputMappingType { AllControllers, Guid, GuidPort }`;
  the profile default is 2 (GuidPort, `src/citra_qt/configuration/config.cpp` l.398).
- PCSX2: `pcsx2/Input/SDLInputSource.cpp` `s_sdl_button_setting_names` (`FaceSouth`…`Misc6`,
  written as `SDL-{pid}/{name}`). The `s_sdl_face_button_names` labels (Cross/Circle/A/B) are used
  only for display.
- DuckStation: `src/util/sdl_input_source.cpp` `s_button_info` (stored names `A B X Y Back Guide
  Start LeftStick … DPadUp … Touchpad`, written as `SDL-{}/{}`). `s_ps_button_info`
  (Cross/Circle/…) is only used when `IsPSControllerType` is true, for display.
- RetroArch: `tasks/task_autodetect.c` `input_autoconfigure_tuple_affinity`.
  `configuration.c` `input_remapping_load_file` reads `input_playerN_btn_<key>`,
  `input_playerN_key_<key>` and `input_playerN_stk_<key>`. `input/input_driver.c` falls back to
  `input_autoconf_binds` when the user bind is unset.
- Ryubing: `src/Ryujinx.Input/GamepadButtonInputId.cs`. `src/Ryujinx.Input.SDL3/SDL3Gamepad.cs`
  `_buttonsDriverMapping` defaults `A`→EAST, `B`→SOUTH, `X`→NORTH, `Y`→WEST, then the ctor
  **reassigns each face slot by `SDL_GetGamepadButtonLabel`** (`LABEL_A or LABEL_CROSS` → A, and
  so on).

## 2. How a per-game layout is selected

| Emulator | Per-game file | Selector | What it loads | Notes |
|---|---|---|---|---|
| **Cemu** | `gameProfiles/<titleid:016x>.ini` (fallback `gameProfiles/default/…`) | `[Controller]` `controller1 = <name>` … `controller8` (1-based) | `controllerProfiles/<name>.xml`, `.xml` forced (`InputManager::apply_game_profile`) | The profile carries its own `<uuid>`, so device and layout are coupled |
| **Dolphin** | GameINI `GameSettings/<GameID>.ini` (merged with the default GameINI) | `[Controls]` `PadProfile1..4`, `WiimoteProfile1..4` (key = `<profile_key>Profile<n>`) | `Config/Profiles/GCPad/<name>.ini` `[Profile]`. The value can be a comma list, and a directory expands to all `.ini` in it; the **first** match is used (`InputConfig::LoadConfig`, `InputProfile::GetProfilesFromSetting`) | A missing profile raises a PanicAlert. A profile includes `Device =` |
| **Eden** | `custom/<titleid>.ini` | `player_N_profile_name = <name>` (empty = "Use global input configuration") | When a game starts, the bindings in the game's own file (`Config::ReadPlayerValues`). `input/<name>.ini` is copied there only when a profile is chosen in Eden's per-game window (`ConfigureInputPerGame::LoadConfiguration`) | The profile and the game's file both contain the `guid:` |
| **RetroArch** | Remaps, first hit wins: `remaps/<core>/<rom basename>.rmp`, then `<core>/<content dir name>.rmp`, then `<core>/<core>.rmp`. With `input_remap_sort_by_controller_enable`, `<core>/<device display name>/…` | File existence | RetroPad→RetroPad remap (`config_load_remap`) | Overrides (`config/<core>/<game>.cfg`) can also set `input_player1_*_btn` |
| **Azahar** | none for input | — | — | The per-game dialog has no Controls tab (`configure_per_game.cpp`), and `ReadControlValues` only runs for the global config (`config.cpp` `ReadValues`). Only the global active `profile=` index exists |
| **PCSX2** | `gamesettings/<SERIAL>_<CRC:08X>.ini` (fallback `_<CRC>` only) | `[EmuCore] InputProfileName = <name>` | `inputprofiles/<name>.ini` as the input layer. Hotkeys come from the base config unless the profile sets `[Pad] UseProfileHotkeyBindings = true` (`VMManager::LoadInputBindings`) | There is **no** `UseGameSettingsForController` in PCSX2. The ticket's wording mixed it up with DuckStation |
| **DuckStation** | `gamesettings/<serial>.ini` (first disc of a disc set) | `[ControllerPorts] UseGameSettingsForController = true` → the game ini's own `[Pad1]`… are used; otherwise `[ControllerPorts] InputProfileName = <name>` | `inputprofiles/<name>.ini` (`System::UpdateGameSettingsLayer`, `UpdateInputSettingsLayer`) | Two mechanisms: an embedded layout or a named profile |
| **Ryubing** | `games/<tid>/Config.json` (full snapshot) | `use_input_global_config: false` | That file's own `input_config` / `player_input_assignments`. With dynamic swap, `devices[].profile_name` → `profiles/controller/<name>.json` (#6) | Per-game is a full copy, not a reference |

## 3. Identifying a controller family

SDL is the common root. The GUID layout is fixed (`SDL_CreateJoystickGUID`, `src/joystick/SDL_joystick.c`):
bytes 0-1 bus (LE16), 2-3 CRC16 of the name, 4-5 vendor, 8-9 product, 12-13 version, 14 driver
signature (`h` = HIDAPI), 15 driver data. All values are little-endian, so DS4 v2 `054c:09cc`
appears as `4c050000cc090000`. `SDL_GetGamepadTypeFromVIDPID` uses `controller_list.h` to classify:

| Family | VID:PID (from `src/joystick/usb_ids.h`, `controller_list.h`) | `SDL_GamepadType` |
|---|---|---|
| DualShock 4 | `054c:05c4`, `054c:09cc` (v2), `054c:0ba0` (dongle) | `PS4` |
| DualSense / Edge | `054c:0ce6`, `054c:0df2` | `PS5` |
| Xbox 360 | `045e:028e` (+ third-party list) | `XBOX360` |
| Xbox One / Series | `045e:02ea`, `02e0` (BT), `0b12` (Series), `02ff` (GIP) and more | `XBOXONE` |
| Switch Pro / Switch 2 Pro | `057e:2009`, `057e:2069` | `NINTENDO_SWITCH_PRO` |
| Steam Deck built-in | `28de:1205` (Neptune) | `STEAM` |
| Steam Controller (2015 / Triton) | `28de:1102/1142/...`, `28de:1302/1303` | `STEAM` |
| **Steam virtual gamepad** | `28de:11ff` (`SDL_IsJoystickSteamVirtualGamepad`) | `UNKNOWN` in the table. SDL replaces it with the real pad's VID/PID/type from the file named by `$SteamVirtualGamepadInfo` (`SDL_steam_virtual_gamepad.c`) |

What each emulator exposes:

| Emulator | Can emukeep read the family from the config alone? |
|---|---|
| Cemu, Eden, Azahar, Ryubing | Yes: VID/PID are inside the stored GUID. Eden and Ryubing zero the CRC; Ryubing also reorders the bytes into .NET GUID layout (#6). Steam-virtual ids hide the real pad. |
| Dolphin | Only by SDL device **name** (`PS4 Controller`, `Xbox Series X Controller`, `Steam Deck`, …) |
| PCSX2, DuckStation | No: `SDL-<n>` is just a player index |
| RetroArch | Only in autoconfig files (`input_vendor_id`/`input_product_id`, decimal), not in user binds |

So `pads` and per-family layouts need emukeep to enumerate live devices itself (SDL or
`/sys/class/input/*/device/id/{vendor,product}`) and join them to the emulator's id form.

**Labels vs positions.** SDL3 gamepad buttons are positional, and labels are a separate query
(`SDL_GetGamepadButtonLabel`, `include/SDL3/SDL_gamepad.h`). SDL2 reported Nintendo pads by
**label** by default (`SDL_HINT_GAMECONTROLLER_USE_BUTTON_LABELS`, default "1", `SDL_hints.h`
on the SDL2 branch). For emukeep, this means the family matters for layout in two places:
Ryubing (labels on SDL3) and SDL2 consumers (Azahar, RetroArch `sdl2`) with a Switch Pro pad.

## 4. The user's existing generalisation (`~/.local/share/emucfg/controller_ds4.py`, `controller_ds4.md`)

The markdown is already a neutral layout in human form: one row per *emulated system*,
mapping each emulated control to a DS4 element (✕ ○ □ △, L1/R1/L2/R2, Share/Options/PS). It
also names two conventions: "1:1" (Sony) and "Nintendo positions" (A = east = ○, B = south =
✕). Hotkeys are one cross-emulator table of combos (Share+Options quit, Share+R1 save, …),
with exceptions listed.

The script hand-renders that table once per emulator:

- A shared list `PS2_PAD` (logical PS button → `SDL-0/<name>`) is reused by PCSX2 and
  DuckStation, then post-patched `A/B/X/Y` → `FaceSouth/East/West/North` because PCSX2's SDL3
  names changed. This is direct evidence of the name drift a neutral vocabulary absorbs.
- Dolphin is expressed in its native names (`DPAD`, `stick()` helpers, `WII_PAD`, PrimeHack
  combos with `&`/`!`), with the combo syntax `@(a+b)`.
- Cemu is a numeric VPAD-id → SDL-code dict. Eden and Azahar use raw joystick indices, with a
  per-emulator comment that the DS4 d-pad is a hat in Eden but buttons 11-14 in Azahar. Each
  emulator has its own hard-coded GUID constant, and USB vs Bluetooth variants are fixed at
  launch by `padmode.py`.
- Hotkey combos are re-spelled per emulator: Dolphin `@(`Back`+`Start`)`, PCSX2/DuckStation
  `SDL-0/Back & SDL-0/Start`, Eden `Controller_KeySeq=Minus+Plus`, PPSSPP `10-196:10-197`.
- Per-game layouts appear only as a separate emulator instance (PrimeHack) and a Dolphin
  profile (`Profiles/Wiimote/classic.ini`). There is no per-game selector use.

The abstraction the user already uses is "emulated control → physical DS4 element, positional
for Nintendo". That is exactly the neutral-vocabulary model, but it is spread across 500 lines
of per-emulator code and hard-wired to one device family.

## 5. Conclusion for emukeep

**Yes, a neutral vocabulary can map to all 8**, if it is:

- **Positional, SDL3-named**: `south east west north`, `dpad_up/down/left/right`,
  `l1 r1` (shoulders), `l2 r2` (trigger axes, with an analog flag), `l3 r3`,
  `back start guide`, `misc1`, `paddle1-4`, `touchpad`, `lx± ly± rx± ry±`. Labels (✕/A/B) are
  only display aliases, chosen per family.
- **Per emulated system** on the left-hand side (GC, Wii Remote + extension, Wii U GamePad,
  Switch, 3DS, PS1/PS2, RetroPad), plus non-button targets: stick pairs, motion source, and
  pointer (Dolphin IR, touchscreen = mouse).
- **With combos as a list of elements.** Each adapter emits its own combo syntax.

The adapter cost, in increasing order:

1. PCSX2, DuckStation, Dolphin: name tables only, so trivial.
2. Cemu: a fixed numeric table.
3. RetroArch: neutral → RetroPad ids for remaps. Never touch autoconfig.
4. Azahar: a fixed table when writing `api:controller`.
5. Ryubing: map position → label per family (flip on Nintendo-label pads).
6. Eden: needs the per-device SDL mapping (raw indices). Either reproduce SDL's mapping for
   known families (HIDAPI layouts for DS4/DS5/Switch Pro/Xbox/Deck are fixed), or query SDL at
   apply time.

Per-game layouts map cleanly to "named profile + per-game selector" in Cemu, Dolphin, Eden,
PCSX2, DuckStation and Ryubing (snapshot), and to remap files in RetroArch. **Azahar cannot do
per-game layouts.**

## Open questions this raises

- Eden raw indices: should emukeep link SDL (for example via a small helper) to resolve
  gamepad → joystick bindings, or ship per-family tables and refuse unknown pads?
- Profiles in Cemu, Dolphin and Eden embed a device id. A per-game profile therefore goes stale
  exactly like the main config, so `pads` must scan `controllerProfiles/*.xml`,
  `Profiles/**.ini` and `input/*.ini`, not just the active files.
- Should per-family layouts (DS4 vs Xbox vs Deck) be a v1 feature, given that PCSX2,
  DuckStation and Dolphin cannot tell families apart in their config?
