# How EmuDeck AutoMap treats custom bindings, and how `pads` can coexist (ticket #4)

Read on 2026-12-09 against `dragoonDorise/EmuDeck` at `ef32537` (2026-12-09) and the app
`EmuDeck/emudeck-electron` at `b06bfcf` (2026-10-06). Line numbers refer to those commits.

## Answer

AutoMap is a launch-time step in EmuDeck's launcher scripts. It runs on **every launch made
through an EmuDeck launcher**, for **Dolphin, Cemu and Ryujinx (Ryubing) only**, and while it
is on it **does not keep custom bindings**: Dolphin's `GCPadNew.ini` and Cemu's
`controller0-3.xml` are replaced by EmuDeck templates each launch, and Ryujinx's
`input_config` is rebuilt from its first gamepad entry. The new app turns it **on by default**
for all three emulators, on Steam Deck and desktop alike. The toggle is stored as
`autoMapDolphin`, `autoMapCemu` and `autoMapSwitch` in `~/.config/EmuDeck/settings.sh`, and
mirrored under `automap` in `settings.json`. On the user's machine all three are `false`.

For `pads`: when AutoMap is on for an emulator, EmuDeck owns that emulator's bindings, and
any fix `pads` writes is overwritten at the next EmuDeck launch. `pads` should detect the
toggle, report those emulators as "managed by EmuDeck AutoMap", and refuse `--fix` on them.
When AutoMap is off, `pads` behaves normally. Its id rules can reuse the forms AutoMap
derives (below), because they match what each emulator writes.

## What it touches and overwrites

| Emulator | Toggle var | Files written | What happens to custom bindings |
|---|---|---|---|
| Dolphin (Flatpak) | `autoMapDolphin` | `GCPadNew.ini` is **copied whole** from EmuDeck's template, then its ABXY/BAYX lines are flipped with sed. Only `Device =` is rewritten in `[GCPad1-4]`, `[Wiimote1-4]` (`WiimoteNew.ini`) and `[Hotkeys]` (`Hotkeys.ini`). In `Dolphin.ini`, `SIDevice0-3` is set to `6` (standard controller) or `0`. In `WiimoteNew.ini`, `Source` is set to `1` or `0`. | GameCube mappings are lost every launch. Wii and hotkey mappings are kept, but their device is reassigned. |
| Cemu (AppImage/native) | `autoMapCemu` | `~/.config/Cemu/controllerProfiles/controller0.xml` to `controller3.xml` are **rewritten whole** from `controllerTemplates/pro.xml`, or `gamepad.xml` for player 0 when there is one pad and a touchscreen. Unused slots get the template with an all-zero uuid and the name "Disconnected". sed also flips ABXY in `controller0.xml` and `Deck-Gamepad-Gyro.xml`. | All lost every launch. Named profiles other than `controllerN.xml` and `Deck-Gamepad-Gyro.xml` are not touched. |
| Ryujinx / Ryubing | `autoMapSwitch` (app key `automap.yuzu`) | `~/.config/Ryujinx/Config.json` `.input_config` is replaced by one entry per detected pad (up to 4). Each entry is a copy of the **first Gamepad entry**, with `player_index`, `id`, `name` and `backend` changed. sed flips `button_a/b/x/y`. If the only pad is a Steam Deck, it also sets `.input_config[0].motion` to the CemuHook DSU. | Player 1's mapping is kept and cloned to every player. The other players' own mappings and per-player keyboard entries are lost. |

Eden, Azahar, PCSX2, DuckStation and RetroArch are not touched. `automap.yuzu` reads as
"all Switch emus" in the app, but only `Ryujinx_set_gamepad_name` reads `autoMapSwitch`.

Sources: `functions/EmuScripts/emuDeckDolphin.sh:263-297` and `:188-200`;
`tools/gamepads/dolphinGamepads.py:140-230`; `functions/EmuScripts/emuDeckCemu.sh:45-67`,
`:356-385` and `:513-519`; `tools/gamepads/cemuGamepads.py:155-203`;
`functions/EmuScripts/emuDeckRyujinx.sh:240-252`, `:352-410` and `:458-466`.

## When it runs

- **On each launch through an EmuDeck launcher script** (`tools/launchers/dolphin-emu.sh`,
  `cemu.sh`, `ryujinx.sh`). The script calls `emulatorInit`, which calls
  `emulatorLaunchFixes`, which calls `<Emu>_launch_fixes`
  (`helperFunctions.sh:1157-1182, 1266-1277`). SRM shortcuts use these launchers, and ES-DE
  launches showed the same overwrite (#1651, comment by K9-guardian).
- Ryujinx also runs it in `Ryujinx_init` (install or "Reset configuration",
  `emuDeckRyujinx.sh:95`). Dolphin and Cemu run it at launch only.
- Launching the emulator binary directly, outside the launcher, skips it (#1651).
- When a launcher opens the emulator UI with no game argument and the toggle is `true`, it
  shows a zenity box: "AutoMap is enabled. You won't be able to change controller settings
  in this emulator" (`helperFunctions.sh:1164-1174`).
- Every launch also runs `git reset --hard && git pull` on `~/.config/EmuDeck/backend`
  (`helperFunctions.sh:1176-1177`), so a local patch to EmuDeck's scripts does not last.

## Default, and how the toggle is stored

- **Storage**: shell vars `autoMapDolphin`, `autoMapCemu` and `autoMapSwitch` in
  `~/.config/EmuDeck/settings.sh` (`vars.sh:2`, `helperFunctions.sh:4`). The launcher sources
  this file. The app keeps the same values in `~/.config/EmuDeck/settings.json` under
  `automap.{dolphin,cemu,yuzu}`, and on install or reconfigure `jsonToBashVars` regenerates
  `settings.sh` from the JSON (`jsonToBashVars.sh:4, 150-153`). **The JSON is the source of
  truth**: an edit to `settings.sh` alone is overwritten the next time the app applies
  settings. The app's Quick Settings page writes `setSetting autoMap<X> …` directly
  (`AutoMapConfigPage.jsx:34-40`).
- **App default**: `automap: {dolphin: true, yuzu: true, cemu: true}` (`App.tsx:175-179`,
  changed from `false` in commit `03ee351`, 2026-08-09). The AutoMap page appears only in
  custom mode on Linux. Easy mode skips it, so the default of all `true` is written
  (`DeviceSelectorPage.jsx:261-268`). EmuDeck support said in #1758 that it "is disabled by
  default", which the app source contradicts.
- **Fallback when the var is unset**: on Steam Deck hardware (DMI `product_name` is
  `Jupiter` or `Galileo`), an empty var means off. Anywhere else, an empty var means
  **on**, because the check only skips on the exact string `false`. A literal `null`
  (`jq` output when `settings.json` has no `automap` key) also counts as on, on both
  platforms.
- **Legacy**: before 2026-08-10 there was a single `autoMap` var. `appImageInit` (run when
  the app starts, `api.sh:6`) converts `autoMap=false` into the three per-emulator `false`
  values (commit `4326bf2`, 2026-09-28).
- **Bug window**: from 2026-09-27 to 2026-09-29, `jsonToBashVars` wrote `automapCemu` (lower
  case m), which no script reads. The fix is commit `c7c655e`. Also, from 2026-08-10 until
  the migration on 2026-09-28, the old `autoMap=false` was ignored. That explains #1651,
  where `autoMap=false` "doesn't do the trick" (2026-08-20). It is also a sign that the
  semantics change often, so `pads` should read the toggle at run time and not hard-code
  it.

## How it derives device ids

All three scripts load the system or Flatpak libSDL3 (falling back to SDL2) through
`ctypes`, and order the pads the same way. If any pad is a Steam Input virtual pad
(`28de:11ff`, with "pad N" in the kernel name under `/sys/class/input/eventX/device/name`),
only those pads are used, sorted by slot. Otherwise, non-builtin pads come first and builtin
ones (Deck, ROG Ally, Legion Go, AYANEO, OneXPlayer, matched by VID/PID or name) last. At
most 4 pads are used.

| Emulator | Id written | Form |
|---|---|---|
| Dolphin | `Device = SDL/<n>/<SDL name>` | `n` counts devices with the same name in SDL order (Dolphin's own SDL device string) |
| Cemu | `<uuid><dup>_<guid></uuid>` | `dup` counts identical GUIDs; `guid` is the **full** 16-byte SDL GUID as 32 hex digits, CRC included (the Cemu form, cf. Cemu #1524) |
| Ryujinx | `"id": "<dup>-<guid>"`, `"name": "<name> (<dup>)"`, `backend` `GamepadSDL3` unless the template already says `Gamepad*` | GUID written in .NET `Guid` layout with the first two bytes (the CRC) set to `0000`, mirroring Ryujinx's CRC-stripped id |

Sources: `dolphinGamepads.py:1-138`, `cemuGamepads.py:110-150`, `ryujinxGamepads.py:1-71`.

These are the same per-emulator rules `pads` needs. The Dolphin and Cemu forms agree with
the use-case notes. Ryujinx's GUID byte order is EmuDeck's reimplementation and should be
checked against Ryubing's `SDL3GamepadDriver` before `pads` relies on it.

## Issues

- **#1438** (2025-04, 26 comments to 2026-09): Ryujinx loses the Deck pad, and the fix is
  reselecting "Steam Virtual Gamepad" by hand. This predates AutoMap and is the stale-id
  problem `pads` targets. AutoMap's Ryujinx path (2026-07-25) is EmuDeck's answer to it.
- **#1651** (2026-07-29, closed after no reply): Dolphin's pad shows "[Disconnected]" after
  each SRM or ES-DE launch, and ES-DE launches "always overwrite" a custom mapping. Support
  blamed AutoMap and suggested `autoMap=false`. That did not work, because of the var
  rename above.
- **#1657** (2026-08-19): Wii controller config swaps broke. Support again pointed to
  AutoMap, and the reporter missed the capital M in `autoMap=false`.
- **#1758** (2026-10-22, open): "dolphin keep resetting controllers setting". Support: "This
  is caused by the new AutoMap feature … it can overwrite any custom controller settings you
  had previously configured … disable AutoMap" in Quick Settings.
- **#1787** (2026-11-13): no rumble in Dolphin with a DS4. Possibly the AutoMap template, not
  confirmed.

## User's machine (read-only)

- `~/.config/EmuDeck/settings.sh:117-119`: `autoMapCemu=false`, `autoMapDolphin=false`,
  `autoMapSwitch=false`. `~/emudeck/settings.sh` is a symlink to it.
- `~/.config/EmuDeck/settings.json`: `"automap": {"dolphin": false, "yuzu": false, "cemu":
  false}`.
- `~/.local/share/emucfg/optimise.sh` forces both files to `false` ("EmuDeck must not
  rewrite the controller profiles at launch"). That is the right pair to set, since the JSON
  regenerates the shell file.
- Machine is a desktop (DMI `B550M Phantom Gaming 4`, `system="cachyos"`), so **an unset
  var would mean AutoMap on**. Deleting the lines would turn it back on.
- `controllerLayout=baxy`, so with AutoMap on, the BAYX swaps would also apply.
- Local backend at `d181675` (2026-11-26). It updates itself on every launch.

## What this means for `pads`

1. **Detect AutoMap per emulator.** Read `~/.config/EmuDeck/settings.sh`, with
   `settings.json` as a cross-check. Treat `true`, `null` or empty as **on**, except on
   Jupiter/Galileo, where empty means off. This mirrors EmuDeck's own checks.
2. **AutoMap on → report-only for that emulator.** `pads` lists the pads and AutoMap's
   bindings, but `--fix` refuses with "EmuDeck AutoMap rewrites <emu> bindings at each
   launch; turn it off (Quick Settings > AutoMap, or `automap.<key>=false` in
   settings.json)". A fix would be wiped at the next launch, and running both would fight.
   Also warn that any custom mapping in the files above is lost on each launch, and since
   when.
3. **AutoMap off → normal `pads`**, including the launch wrappers calling `pads --fix --yes`.
   This is the user's case.
4. **`apply` must not fight AutoMap either**. If the intent file sets keys in
   `GCPadNew.ini`, `controllerN.xml` or `input_config` while AutoMap is on, the launch
   overwrites them. `apply` should warn on the same toggle.
5. **Reuse AutoMap's id rules** as the reference for Dolphin and Cemu, and its player order
   (Steam Input slot first, then external before builtin) as `pads`' default assignment.
   AutoMap uses this to fix drift on each launch, which is close to what `pads --fix` does.
   Disabling AutoMap is how the user keeps their custom mapping.
6. Eden, Azahar, PCSX2, DuckStation and RetroArch are not affected by AutoMap. `pads` is
   the only id-drift fixer for them.

## Limits

- Not run on hardware. These findings come from reading the code, not from watching a
  launch.
- Whether ES-DE's default find rules call EmuDeck's launchers was inferred from #1651, not
  read in ES-DE's `es_find_rules.xml`.
- The app state merge was not traced. An existing `settings.json` from before 2026-08-09
  has `automap: false` as a scalar. On it, `jq .automap.cemu` fails ("Cannot index boolean",
  checked with jq), so `setSetting` writes an empty value, which counts as **on** on desktop
  and off on Deck. Whether the app ever rewrites the JSON in that shape was not verified.
