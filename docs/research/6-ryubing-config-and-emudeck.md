# Ryubing: config and binding format, and where EmuDeck puts it

Ticket: maxenceng/emukeep#6. Researched 2026-12-09 from source.

Sources read (pinned):

- Ryubing (the Ryujinx continuation), canonical repo `https://git.ryujinx.app/ryubing/ryujinx`, `master` at `c2c26dee1a1a` (2026-12-09). Cross-checked against tag `1.4.0` (latest stable) and `1.3.3` (last SDL2 stable). Latest Canary release is `1.4.6`.
- EmuDeck backend, `https://github.com/dragoonDorise/EmuDeck`, `main` at `ef32537277d3` (2026-12-09).
- Flathub app `io.github.ryubing.Ryujinx` (appstream API).

Paths below are relative to `src/` in Ryubing and to the repo root in EmuDeck.

## 1. Where Config.json lives

`Ryujinx.Common/Configuration/AppDataManager.cs` (`Initialize`):

- Base dir is `<ApplicationData>/Ryujinx`. On Linux, .NET maps `ApplicationData` to `$XDG_CONFIG_HOME`, falling back to `~/.config`, so the usual path is `~/.config/Ryujinx`. The constant is `DefaultBaseDir = "Ryujinx"`: the fork did **not** rename the directory.
- **Portable mode**: if a `portable/` directory exists next to the executable (`AppDomain.CurrentDomain.BaseDirectory`), that becomes the base dir.
- **Custom mode**: a base dir passed on the command line (`--root-data-dir`) wins if the directory exists.
- Fixed subdirectories of the base dir: `games/`, `profiles/`, `system/` (keys).

`Ryujinx/Program.cs` (`ReloadConfig`): the config file name is `ReleaseInformation.ConfigName`, which is `Config.json` unless the build template replaces it. The lookup order is `Config.json` next to the executable first, then `<base>/Config.json`. If neither exists, Ryubing writes the defaults to `<base>/Config.json`.

Flatpak (`io.github.ryubing.Ryujinx`): by the same .NET rule, the config should be at `~/.var/app/io.github.ryubing.Ryujinx/config/Ryujinx/Config.json`. I inferred this and did not check it against the manifest (fetching the Flathub repo failed). Flathub ships **1.3.3**, which is older than the current builds and uses the SDL2 config version 70.

## 2. Schema version and migration on load

`Ryujinx/Systems/Configuration/ConfigurationFileFormat.cs`: `public const int CurrentVersion = 73;`. It is the same in stable 1.4.0 and in master. Stable 1.3.3 had 70.

`ConfigurationState.Migration.cs`, `Load(cff, path, titleId)`:

1. If `version < 0` or `version > CurrentVersion`, Ryubing logs "Unsupported configuration version", **renames the file to `Config.json.<yyyy-MM-dd_HH-mm-ss>.invalid`** and loads defaults. So when an older build reads a newer config, it throws the config away.
2. Otherwise it runs every migration whose key is greater than the file's version, in order. The keys are 2, 3, 4, 5, 8, 9, 10, 11, then 60 to 72; there are no entries for 12 to 59. Each migration is a lambda that sets fields. Examples: 61 adds a `led` block to each controller entry, 71 changes `audio_backend` from SDL2 to SDL3, 72 sets `gc_low_latency`.
3. If anything was migrated (or a game-dir path was pruned because it no longer exists), it re-serialises the whole POCO with `ToFileFormat().SaveConfig(path)`.

`ConfigurationFileFormat.TryLoad`: if deserialisation throws, or `version == 0`, the load fails. `Program.ReloadConfig` then also **renames the file to `.invalid` and loads defaults**. One way to trigger this is an `input_config` entry whose `backend` is not a known enum value: `JsonInputConfigConverter.Read` throws `Unknown backend type`, so one bad input entry costs the whole config.

Serialiser behaviour (`Ryujinx.Common/Utilities/JsonHelper.cs`):

- Keys are snake_case (`SnakeCaseNamingPolicy`). Trailing commas and comments are allowed. Output is indented.
- Unknown keys are ignored on read (System.Text.Json default) and **dropped on the next save**, because the save re-serialises the typed object.
- A missing key gets the CLR default (0, false or null), **not** the app default. Migrations run only when the version goes up, so they do not fill it in.

## 3. `input_config` entries

`Ryujinx.Common/Configuration/Hid/InputConfig.cs`, plus `Controller/StandardControllerInputConfig.cs`. `input_config` is a list, with one entry per player that is set up.

| key | type / values | notes |
|---|---|---|
| `version` | int, `InputConfig.CurrentVersion = 1` | per-entry version |
| `backend` | `WindowKeyboard`, `GamepadSDL2`, `GamepadSDL3` (`Invalid` throws) | `GamepadSDL2` is still accepted for back-compat. Both SDL values deserialise to the same controller class and run on the SDL3 driver. Nothing rewrites SDL2 to SDL3. |
| `id` | string | device id, see below. For the keyboard it is the keyboard driver's id. |
| `name` | string | display only, not used for matching |
| `controller_type` | `ProController`, `Handheld`, `JoyconPair`, `JoyconLeft`, `JoyconRight`, `Gamecube`, `Pokeball`, `NES`, `NESHandheld`, `SNES`, `N64`, `Genesis`, `SystemExternal`, `System` | string enum (`[Flags]` in code) |
| `player_index` | `Player1` to `Player8`, `Handheld`, `Unknown`, `Auto` | string enum. `NpadManager` uses it as the array slot. |
| `enable_dynamic_gamepad_swap` | bool | newer. It lets a keyboard config promote to a gamepad. |
| controller-only | `deadzone_left/right`, `range_left/right`, `trigger_threshold`, `left_joycon`, `right_joycon`, `left_joycon_stick`, `right_joycon_stick`, `motion`, `rumble`, `led` | button maps are nested objects such as `"button_a": "B"` |

There is also a second, newer list with the top-level key `player_input_assignments` (`PlayerInputAssignment.cs`; it is present in 1.4.0 and in config version 73). It also stores device ids:

```json
{ "player_index": "Player1", "enable_dynamic_input_swap": false,
  "devices": [ { "type": "Controller", "id": "0-00000003-28de-0000-ff11-000001000000", "profile_name": "Deck" } ] }
```

The related top-level key `allow_duplicate_device_assignment` is a bool.

When dynamic swap is **off**, `NpadController.UpdateDriverConfiguration` opens only `input_config[].id`, so a stale id in `player_input_assignments` has no effect. When it is **on**, the controllers listed under `devices[].id` are the ones opened, and `devices[].profile_name` is loaded from `profiles/<controller|keyboard>/<name>.json` (`NpadController.TryLoadAssignedProfile`). A pad fixer therefore has to rewrite ids in **both** places.

## 4. How the SDL gamepad id string is built

`Ryujinx.Input.SDL3/SDL3GamepadDriver.cs`, `SDLGuidToString` + `GenerateGamepadId`:

- It takes the 16-byte SDL GUID `b[0..15]` from `SDL_GetJoystickGUIDForID`.
- It formats the bytes as `b2b3 b1b0 - b5b4 - b6b7 - b8b9 - b10..b15`, parses that as a .NET `Guid`, then **replaces the first 4 hex characters with `0000`**. This drops the CRC bytes, which SDL derives from the device name ("to make it stable").
- It prefixes `"<n>-"`, where `n` starts at 0 and goes up while that string is already taken by a connected pad. The result is `<n>-0000<bus LE16 shown BE>-<vendor>-<b6b7>-<product bytes in raw order>-<b10..b15 hex>`.
- Example: Steam Input's virtual pad (28de:11ff, bus 3) gives `0-00000003-28de-0000-ff11-000001000000`. An Xbox 360 pad gives `0-00000003-045e-0000-8e02-...`. The product appears byte-swapped (`11ff` is written `ff11`).
- Joy-Con pairs get a synthetic id `"<leftId>_<rightId>"`. `SDL3JoyConPair.Id` is also the literal `"JoyConPair"`.
- The SDL2 build (1.3.3, `SDL2GamepadDriver.GenerateGamepadId`) marshals the GUID straight into `System.Guid`, which gives `b7b6` in the third group instead of `b6b7`. Those bytes are 0 for ordinary USB/Bluetooth pads, so in practice the id stays the same across the SDL2 to SDL3 switch.

What this means for matching:

- `n` depends on **enumeration order among identical pads**. Two identical pads can swap `0-`/`1-`.
- The GUID still carries bus type, version and the driver-signature bytes (b14/b15). The same physical pad over USB and over Bluetooth, through HIDAPI and through evdev, or behind Steam Input (28de:11ff) gives **different ids**.

## 5. What happens when the stored id matches no connected pad

1. `GetInstanceIdFromId(id)` does an exact ordinal string match against connected pads. With no match it returns instance id 0.
2. `SDL_OpenGamepad(0)` returns null, so `GetGamepad` returns null and `NpadController.IsAvailable` is false.
3. In `NpadManager.ReloadConfiguration`, if the entry is a controller entry and dynamic swap is off, `TryGetKeyboardFallback` substitutes a **default keyboard config** for that player, at runtime only: `InputConfigDefaults.CreateDefaultKeyboardConfiguration`, keeping `controller_type` and `player_index`. If no keyboard is available, the player slot is left empty.
4. Nothing is written back to `Config.json`, and there is **no fuzzy match** on GUID without the index, on vendor/product, or on name.
5. `HandleOnGamepadConnected` / `Disconnected` call `ReloadConfiguration` again, so plugging in the exact-id pad later binds it.

The user sees the game start with the wrong controls or no controls, and gets no error. emukeep `pads` is aimed at exactly this case.

## 6. Per-game configs

`Program.GetDirGameUserConfig`: `<base>/games/<titleIdBase as x16 lowercase>/Config.json`. When a game starts, `MainWindowViewModel` tries this file and, if it loads, uses it as the whole config (`ConfigurationState.Instance.Load(..., titleId)`).

- It is a **full `ConfigurationFileFormat` snapshot**, not a delta. It has its own `version` and goes through the same migrations, with the same `.invalid` renaming.
- A few global-only fields are ignored when `titleId` is set: update checker, confirm-exit, window state, and similar.
- `use_input_global_config: true` in the per-game file makes the game use the **global** file's `input_config` / `player_input_assignments` (`AppHost.Start`). With `false`, the per-game file's own `input_config` is used, which is one more copy of the device ids.
- For `prune`, every key in a per-game file is "set". A duplicate of a global value is the normal case, not a sign of a deliberate override, so prune has to compare values. It cannot just report which keys are present.

## 7. Profiles

`<base>/profiles/controller/*.json` and `<base>/profiles/keyboard/*.json`. Each file is a single `InputConfig` object, with the same schema as one `input_config` entry, and is saved and loaded from the Input settings UI. When a profile is used for a dynamic-swap device, `TryLoadAssignedProfile` overwrites its `id`, `name` and `player_index` with the live pad's values, so the stored `id` in a profile is not used for matching.

## 8. EmuDeck

All of this is in `functions/EmuScripts/emuDeckRyujinx.sh` unless noted otherwise.

- **Install**: it is **not an AppImage**. EmuDeck queries `https://git.ryujinx.app/api/v1/repos/Ryubing/Canary/releases/latest`, which is the **Canary** channel, downloads the `linux_x64.tar.gz` (or arm64) build, and extracts it to `$emusFolder/publish/`, i.e. `~/Applications/publish/` (`vars.sh`: `emusFolder="$appFolder"="$HOME/Applications"`), binary `publish/Ryujinx`. `Ryujinx_emuPath="$emusFolder/publish"`. The launcher `tools/launchers/ryujinx.sh` runs `publish/Ryujinx.sh` and, if that is missing, falls back to `flatpak run <first app id matching Ryujinx>`.
- **Config**: `Ryujinx_configFile="$HOME/.config/Ryujinx/Config.json"`. This is user-profile mode, not portable. EmuDeck also manages `profiles/controller/Deck.json`.
- **Symlinks**:
  - `~/.config/Ryujinx/games` points to `$storagePath/ryujinx/games/`. This is where **per-game configs end up**, so emukeep must follow the symlink.
  - `bios/ryujinx/keys` points to `~/.config/Ryujinx/system`.
  - `bis/user/save` and others are linked into `saves/ryujinx/`.
- **Template**: `configs/Ryujinx/Config.json` has `version: 73`, a single `input_config` entry (`GamepadSDL3`, id `0-00000003-28de-0000-ff11-000001000000` = Steam virtual pad, `ProController`, `Player1`), `enable_keyboard: false`, `use_input_global_config: false`, a `player_input_assignments` entry with the same id and `profile_name: "Deck"`, and the ROM path `/run/media/mmcblk0p1/Emulation/roms/switch`, which `Ryujinx_setEmulationFolder` replaces with `sed`. `configEmuAI` copies the template over the user's config at init (`Ryujinx_init`) and also at update (`Ryujinx_update`, which passes `"yuzu"` as the emu name).
- **Other writes**: `jq` sets `system_language`/`system_region`, `docked_mode`/`res_scale` (`Ryujinx_setResolution`), and `sed` swaps the ABXY layout on `"button_x": "Y"`-style strings across the whole file.
- **AutoMap** (`Ryujinx_set_gamepad_name`). It runs from `Ryujinx_init` and, through `emulatorInit` and then `emulatorLaunchFixes` and `Ryujinx_launch_fixes`, **every time the game is launched through EmuDeck's launcher**:
  - Gate: it is skipped when `autoMapSwitch == "false"`. On a Steam Deck (Jupiter or Galileo) it is also skipped when `autoMapSwitch` is unset. On other hardware, unset means it **runs**. `autoMapSwitch` comes from the `.automap.yuzu` key of the settings JSON (`functions/jsonToBashVars.sh`).
  - `tools/gamepads/ryujinxGamepads.py` loads libSDL3 through ctypes and **re-implements Ryubing's id algorithm** (`"%d-0000%02x%02x-..."` with a per-GUID duplicate counter). It orders external pads before built-in ones (Deck 28de:1205, Ally, Legion Go, ...), caps the list at 4 pads, and names them `"<name> (n)"`. When more than one pad is present, the script hides Steam's virtual pad 28de:11ff through `SDL_*_IGNORE_DEVICES`. **Corrected by #15:** the launcher exports it in its own shell, so Ryubing inherits it too; that is why AutoMap's ids match what Ryubing sees (see [15-ryujinx-guid-order.md](15-ryujinx-guid-order.md)).
  - `jq` then **replaces the whole `input_config`** with one entry per detected pad. Each entry is a **clone of the first gamepad entry** (the template), with `player_index`, `id` and `name` overwritten and `backend` kept or set to `GamepadSDL3`. Players 2 to 4 inherit player 1's button map. `player_input_assignments` is **not touched**. With a single Steam Deck pad, `motion` is set to CemuHook DSU `127.0.0.1:26760` (sdgyrodsu).
  - `Ryujinx_launch_fixes` also checks for any `input_config[].backend` starting with `GamepadSDL2`. If it finds one, it reinstalls the latest Canary and **re-runs `Ryujinx_init`, which overwrites the config with the template**.

## 9. What this means for an emukeep adapter

- **Locate**: check for `portable/` next to the binary, then `$XDG_CONFIG_HOME/Ryujinx`, then the Flatpak path `~/.var/app/io.github.ryubing.Ryujinx/config/Ryujinx`. EmuDeck installs are always `~/.config/Ryujinx` with a binary at `$emusFolder/publish/Ryujinx` (a tarball, so neither the AppImage nor the Flatpak update path applies). Per-game configs are at `games/<tid>/Config.json`, which can be a symlink into `Emulation/storage`.
- **apply**: edit the JSON **in place**, keep unknown keys, and never drop keys, because a missing key becomes 0/false/null rather than the app default. Keep `version` as it is. Do not write a `version` higher than the installed build's `CurrentVersion`, or Ryubing renames the file to `.invalid` and loads defaults. Validate `backend` enum values before writing, for the same reason.
- **pads**: the id is a deterministic function of the SDL3 GUID, so emukeep can compute it the way EmuDeck's Python helper does. Use an exact string match. A stale id can be in up to five places:
  - `input_config[].id` in the global config;
  - `player_input_assignments[].devices[].id` in the global config;
  - the same two places in each `games/*/Config.json` that has `use_input_global_config: false`;
  - optionally, profile files.

  For a clean fix: match on GUID without the `<n>-` prefix (and ideally vendor/product), then reassign the index. Watch for the Steam virtual pad (28de:11ff) and the raw Deck pad (28de:1205) both being visible.
- **Conflict with EmuDeck AutoMap**: when AutoMap is on, EmuDeck rewrites `input_config` on every launch and overwrites the whole config on `update`/`resetConfig`. Any binding emukeep writes is lost when the game is launched through EmuDeck. The adapter should detect AutoMap (`autoMapSwitch` in `~/.config/EmuDeck/settings.sh` or the settings JSON) and warn, or treat EmuDeck as the owner of input.
- **check-update**: version handling is all or nothing. An older build discards a newer config, and the same goes for a downgrade or rollback. A newer build migrates and saves only when the version went up. Running the new build against a scratch copy and diffing works, but expect the schema to change only at version bumps, plus the silent removal of keys the serialiser no longer knows. EmuDeck tracks Canary, so version bumps arrive sooner than on stable.
- **prune**: per-game files are full snapshots, so emukeep has to compare each value against the global config. Many "duplicates" are just inherited copies.
