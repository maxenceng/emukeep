# Use case: emulator settings that survive emulator updates

Converged from the idea map `ideas/personal-hobby-project` (UC1) on 2026-12-09. Node ids (n16, n28…) refer to that map.

## The problem and who hits it

People who run several standalone emulators on Linux or a Steam Deck under a frontend
(EmuDeck, RetroDECK, ES-DE) tune their configs by hand: controller bindings, hotkeys,
graphics. Three things undo that work, and nothing tells them before they sit down to play:

1. **Frontend resets.** EmuDeck's reset copies its template over the whole file (a `.bak` is
   kept); its update skips existing files, so new defaults never arrive either. RetroDECK's
   reset overwrites custom changes. No tool keeps the user's tweaks as a delta and re-applies
   them over a reset ([n16](../../ideas/personal-hobby-project/research/n16-user-config-layer-over-frontend-defaults.md)).
2. **Emulator self-migration.** A new emulator build loads an old config and renames, drops
   or resets keys. Ryujinx-family emulators migrate `Config.json` on load; Dolphin and Qt
   yuzu forks write on clean exit ([n28](../../ideas/personal-hobby-project/ideas/n28-test-a-new-emulator-version-against-your.md)).
3. **Controller identity drift.** Bindings are stored against a device id (SDL GUID, a
   Dolphin device string, a Ryubing device Id). When an emulator's bundled SDL or its stored
   GUID form changes, saved bindings stop matching the pad. Upstream this is documented for
   Cemu, which stores the full GUID while most emulators zero its name-CRC bytes
   ([Cemu #1524](https://github.com/cemu-project/Cemu/issues/1524), a Windows/SDL report);
   locally, Eden 0.2.x changed its GUID form and broke the user's binding (commit `62e5996`).
   EmuDeck 2.7's AutoMap also rewrites Device lines ([n3](../../ideas/personal-hobby-project/map.md)), though the user has it
   turned off (`optimise.sh`).

**The user hits problems 2 and 3 today, and avoids problem 1 only by discipline.** Their
private repo `maxenceng/emuscripts` (`~/.local/share/emucfg`, 12 commits) is a home-made
answer ([n116](../../ideas/personal-hobby-project/research/n116-where-do-the-user-s-per-game-bindings-ac.md)). Its README says
never to use EmuDeck's update or "Reset configuration", and `install.sh --configure`
re-applies everything from scratch, which is how a reset is survived today:

- `controller_ds4.py` writes one DualShock 4 layout into the global config of 11 emulators,
  with a hand-read GUID per emulator because "GUIDs were read from each emulator's own SDL
  build (they differ)": Eden zeroes the name-CRC bytes, Cemu's USB and Bluetooth GUIDs
  differ.
- `padmode.py` switches Eden, Azahar and Cemu between the USB and Bluetooth GUID before
  every launch.
- `emu-update.sh` backs up configs, updates binaries only, then re-applies everything with
  `install.sh --configure`, and its README warns never to use EmuDeck's update or reset.
- Commit `62e5996` "Fix Eden controller ID" is a drift fix done by hand.

The script works for one machine, one controller and hard-coded paths. It cannot tell the
user what an update *changed* before re-applying, and a stale GUID is found by a dead pad
mid-session.

## Evidence

| Node | What it establishes | Source |
|---|---|---|
| n16 (resolved) | No tool keeps emulator tweaks as a delta with a 3-way merge over a frontend reset; RetroDECK's INI patch engine was used once, for one migration | [report](../../ideas/personal-hobby-project/research/n16-user-config-layer-over-frontend-defaults.md) |
| n28 (holds, 4) | No tool runs a new emulator build against a copy of the user's config and reports changed keys | [page](../../ideas/personal-hobby-project/ideas/n28-test-a-new-emulator-version-against-your.md) |
| n47 (holds, 4) | Device-id drift breaks saved profiles; each emulator stores device identity differently | [page](../../ideas/personal-hobby-project/ideas/n47-controller-guid-drift-linter-for-emulato.md) |
| n48 (holds, 4) | RetroArch overrides, Dolphin GameINIs and Cemu gameProfiles are deltas over global | [page](../../ideas/personal-hobby-project/ideas/n48-prune-per-game-overrides-that-duplicate.md) |
| n110 (resolved) | `.rmp` remaps write only changed binds, but always restate device/port/turbo keys, and remaps are first-match (game > dir > core) | [report](../../ideas/personal-hobby-project/research/n110-do-retroarch-remap-files-store-only-chan.md) |
| n116 (resolved) | The user's bindings are per emulator, not per game; EmuDeck's shipped Dolphin GameINIs pointed 11 Wii games at profiles that don't exist | [report](../../ideas/personal-hobby-project/research/n116-where-do-the-user-s-per-game-bindings-ac.md) |
| n17 (resolved) | Eden per-game INIs share a schema between Android and desktop, but bindings carry `engine:android` GUIDs | [report](../../ideas/personal-hobby-project/research/n17-eden-per-game-export-portability.md) |

## The solution

Turn emuscripts into a published tool (working name **emukeep**) with one model at its
centre: **the user's settings are a small declarative file of intent, separate from the
emulators' own config files**, and the tool compiles that intent into each emulator's format.
That model is what `controller_ds4.py` and `install.sh --configure` already do with
hard-coded values; the first command makes it generic, and the others build on it:

1. **`emukeep apply [<emulator>]`** (the baseline-claimed core, made generic). Writes every
   key in the intent file into each emulator's config and leaves every other key as the
   emulator or frontend set it. This is what survives a frontend reset (problem 1) and what
   `emu-update.sh` calls after an update, in place of `install.sh --configure`.
2. **`emukeep check-update <emulator> <new-build>`** (n28). Copies the live config to a
   scratch dir, runs the new build there under a nested display, closes it cleanly (not a
   kill, because Dolphin and yuzu forks write on exit), and diffs before/after key by key:
   renamed, dropped, reset. Report only; nothing is written to the real config.
   `emu-update.sh` runs it for each AppImage emulator before swapping the binary, and holds
   back the update when a key the intent file sets is renamed or dropped.
3. **`emukeep pads`** (n47). Lists connected controllers through SDL with each emulator's
   GUID form (full, CRC-zeroed, Cemu's `0_` prefix, USB vs Bluetooth), then lists every
   binding whose device id matches no connected device. Each emulator's GUID rule is tied
   to a version range, since the form changes between builds (Eden 0.2.x). `--fix --yes
   <emulator>` rewrites the id without prompting; the launch wrappers call it before every
   launch, replacing `padmode.py` with the same automatic behaviour.
4. **`emukeep prune`** (n48), second priority. Lists per-game overrides whose value equals the
   effective global value, and per-game files that point at profiles that don't exist (the
   EmuDeck GameINI case). Dry run by default; `--apply` writes with backups. Keys the intent
   file marks as pinned are never pruned. The user's own setup has nothing left to prune
   (the 11 broken GameINI references were removed on 2026-11-21, n116), so this command
   serves other EmuDeck users first and is tested on EmuDeck's shipped GameSettings.

**Conditions the checks added:**

- check-update must close each emulator gracefully; which emulators write on start and which
  on exit is still open (n127) and decides how each adapter runs.
- prune must not delete a key the user pinned on purpose (n48 viability), and must treat
  RetroArch remaps as first-match, not merged (n110).
- pads must carry per-emulator rules for how it derives the GUID (n47 viability; the user's
  own Eden/Cemu notes).
- Scope is the user's emulators first: Cemu, Eden, Dolphin, RetroArch, Azahar, PCSX2,
  DuckStation. Android (n17) is out of the first version.
- check-update covers the AppImage emulators (Cemu, Azahar, PCSX2, DuckStation, RPCS3) in
  the first version. Eden, Dolphin and RetroArch are Flatpaks that `flatpak update` replaces
  in place; running a candidate build first needs a pinned Flatpak commit or a parallel
  install (open, n117 extended to all three).

## Acceptance criteria

1. `apply` after EmuDeck's "Reset configuration" of Cemu leaves every key the intent file
   sets at the intent value, and every other key at the value EmuDeck's template wrote.
2. `emu-update.sh` no longer calls `install.sh --configure`; it calls `apply`, and the
   user's controller and graphics settings are identical before and after a run (diff of
   the configs it touches, ignoring keys the intent file does not set).
3. Given a recorded pair of Cemu AppImages where the newer one renames or drops a key in
   `settings.xml` that the intent file sets, `check-update` names that key in its report. The
   pair and the expected key are written in the test fixture. If no such Cemu pair exists,
   the test uses a synthetic config whose key the newer build is known to rewrite.
4. `check-update` leaves the real config byte-identical (checksum before and after).
5. `emu-update.sh` holds back an AppImage update whose `check-update` report names a key the
   intent file sets, and sends a desktop notification naming the key.
6. With the DualShock 4 on Bluetooth, launching Eden, Azahar and Cemu from ES-DE works; after
   plugging it in by USB, launching each again works with no manual step. `padmode.py` is
   deleted from emuscripts.
7. With Eden 0.2.x installed and Eden's config holding the pre-0.2 GUID `05008fe5…` form,
   `pads` reports the Eden binding as stale (a replay of commit `62e5996`).
8. `prune`, run on a fixture copied from EmuDeck's shipped Dolphin GameSettings with its
   missing-profile references, lists those references and no key the intent file marks as
   pinned.
9. `prune` without `--apply` writes no file (mtime of every scanned file unchanged).
10. With `$HOME` set to an empty fixture tree in EmuDeck layout, every command runs, and a
    grep of the repo finds no `/home/` path.
11. The README states, for each supported emulator, which commands work, with the emulator
    version tested.

## Still open

- n127: which emulators write config on start vs only on exit.
- n123: how often bindings actually go stale on SteamOS, i.e. how much `pads` matters to
  anyone without a Bluetooth/USB switch.
- n117: whether a Flatpak emulator can be pointed at a scratch config dir (needed by
  check-update for Dolphin, which EmuDeck installs as Flatpak).
- Whether to evolve `maxenceng/emuscripts` in place or start a new repo and keep emuscripts
  as the user's own intent file.

## Attacks

1. **FATAL MISSING, frontend resets got no command or test.** *Fixed*: added `apply` as
   command 1 with AC1 (survives EmuDeck's reset of Cemu) and AC2 (`emu-update.sh` uses it).
   Also corrected the claim that the user "hits all three": they avoid resets by discipline
   (README) and have AutoMap off (`optimise.sh`, verified).
2. **MAJOR BREAKS, AC4's target no longer exists on the user's setup.** *Fixed*: verified only
   the five `classic` references remain and `classic.ini` exists; prune is now second
   priority, framed as serving other EmuDeck users, and AC8 tests a fixture from EmuDeck's
   shipped GameSettings.
3. **MAJOR BREAKS, deleting padmode.py makes USB/Bluetooth manual.** *Fixed*: verified the
   three wrappers call `padmode.py`; `pads --fix --yes` is now called by the wrappers, and
   AC6 requires launching after a USB switch with no manual step.
4. **MAJOR BREAKS, GUID forms change between emulator builds.** *Fixed*: GUID rules are tied
   to version ranges, and AC7 replays commit `62e5996`.
5. **MAJOR MISSING, check-update has no new binary for Flatpak emulators.** *Fixed*: verified
   Eden, Dolphin and RetroArch are Flatpaks and Ryubing is not installed; check-update v1
   covers the AppImage emulators, AC3 names a Cemu pair, AC5 wires it into `emu-update.sh`
   with a hold-back. Flatpak support is open (n117 extended).
6. **MINOR VAGUE, AC1 and AC6 not yes/no.** *Fixed*: AC3 names the emulator and puts the
   pair and key in the fixture; AC10 uses an empty `$HOME` fixture plus a grep.
7. **MINOR WRONG, Cemu #1524 is about Windows.** *Fixed*: problem 3 now says what the issue
   shows (Cemu stores the full GUID; others zero the CRC bytes) and cites `62e5996` as the
   local case.

No attack stands.

