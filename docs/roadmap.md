# Roadmap

How to get from the design (map [#1](https://github.com/maxenceng/emukeep/issues/1)) to a
v1 that replaces emuscripts. A build ticket starts as a **draft**: run `/ticket refine <n>`
(acceptance criteria) before `/ticket start <n>`. Dependencies are set on the issues, so a
ticket's "blocked by" list is the source of truth; this page is the reading order.

## Where things stand

- Design decisions #2–#25 and #52–#56: all closed, so map #1's frontier is empty.
- Done: phase 1, the foundation: #26 project setup, #27 intent loading, #28 config codecs, #29
  adapter trait and generic file adapter, #64 `emukeep doctor`.
- Done: phase 2, settings survive a reset: #30 Dolphin adapter, #34 PCSX2 adapter, #35
  DuckStation adapter, #39 `emukeep apply`, #38 EmuDeck and ES-DE frontend adapters.
- Done: phase 3, remaining emulators: #31 Eden adapter, #32 Cemu adapter, #33 Azahar adapter,
  #36 RetroArch adapter, #37 Ryubing adapter.
- Done: phase 4, controllers: #40 SDL3 layer and physical pad identity, #41 `emukeep pads`,
  #43 controller layouts and hotkey sets.
- Done: phase 5, display and launch: #42 display detection and profile matching, #44
  `emukeep launch`.
- Done: phase 6, updates: #45 `check-update` probe engine, #46 Flatpak candidates, #47
  `emukeep update` and rollback.
- Done: phase 7, import and multi-disc: #58 `merge-discs`, #59 `import` core, #60 Switch, #61
  PS3, #62 PS4 and #63 Wii U.
- Done: phase 8, finish: #48 `emukeep prune`, #70 layout refusal, #75 RPCS3 and shadPS4 patches,
  #76 the first run, #138 its check on real emulators, #50 the user docs and #151 the Flatpaks
  emukeep does not update.
- In progress: phase 9, what v1 still needs. Its first fixes are done: #140, the `config.yml` a new
  RPCS3 writes, #142, the Dolphin version tables up to 2612, and #154, the Azahar and Ryubing ones up
  to 2128.0-alpha1 and Canary 1.4.18. So are #145, player 2 when only one pad is connected, and #170,
  the rules of the Rust skill that `make verify` now holds. The rest are drafts, so nothing is ready
  to start. #181, the first `apply` that failed for a game with both a layout and a native entry, is
  fixed, and #186 runs `apply` over every combination of settings. #190 removed every code comment, and
  `make verify` now fails on a new one. #192 has `import` finish an update that a killed run left halfway.
  #180, a game's Eden layout that gave that game keyboard controls,
  is fixed. The known bugs come first, and the next to refine is #187.
- Next: phase 10, releases. All its tickets are drafts.

**v1 is done when** every supported emulator is feature complete and several pads are managed (#165).
That is phase 9. Native recomps come after v1 (#164).

## Phase 0: import design (done)

- [x] #52, #53 research · #56 tools are detected only, never shipped · #54 `import` · #55 `merge-discs`

## Phase 1: foundation (done)

- [x] #26 Rust project, CI and release build
- [x] #28 config codecs that round-trip byte-identically
- [x] #27 load and validate the intent dir
- [x] #29 adapter trait, version data tables, generic file adapter
- [x] #64 `emukeep doctor`: what each feature needs, checked before it is used

**Done when** an intent dir loads, and every codec round-trips the fixture configs unchanged.

## Phase 2: first win, settings survive a reset (done)

- [x] #30 Dolphin adapter
- [x] #34 PCSX2 adapter
- [x] #35 DuckStation adapter
- [x] #39 `emukeep apply`
- [x] #38 EmuDeck and ES-DE frontend adapters

**Done when** `apply` replaces `install.sh --configure` for these emulators and the configs it
touches diff clean against today's.

## Phase 3: remaining emulators (done)

- [x] #31 Eden adapter
- [x] #32 Cemu adapter
- [x] #33 Azahar adapter
- [x] #36 RetroArch adapter
- [x] #37 Ryubing adapter

## Phase 4: controllers (done)

- [x] #40 SDL3 layer and physical pad identity
- [x] #41 `emukeep pads`
- [x] #43 controller layouts and hotkey sets

**Done when** padmode.py and controller_ds4.py can be deleted.

## Phase 5: display and launch (done)

- [x] #42 display detection and profile matching
- [x] #44 `emukeep launch`

**Done when** ES-DE launches every emulator through `emukeep launch` and the `*-run.sh`
scripts and padquit can be deleted.

## Phase 6: updates (done)

- [x] #45 `check-update` probe engine
- [x] #46 Flatpak candidates
- [x] #47 `emukeep update` and rollback

**Done when** emu-update.sh and its timer can be deleted. Needs phases 2–3, not 4–5.

## Phase 7: import and multi-disc

- [x] #58 `emukeep merge-discs`
- [x] #59 `emukeep import` core: watch folders, archives, Trash, notifications
- [x] #60 Switch
- [x] #61 PS3
- [x] #62 PS4
- [x] #63 Wii U

**Done when** emu_import.py, m3u_merge.py and ps3_install_pkgs.sh can be deleted.

## Phase 8: finish (done)

- [x] #48 `emukeep prune`
- [x] #70 refuse layouts for an emulated system no adapter knows
- [x] #75 enable RPCS3 and shadPS4 patches
- [x] #76 open emulators for configuration so their config files exist
- [x] #50 README support table and user docs
- [x] #138 script the check on real emulators, on decoy homes
- [x] #151 decide what updates ES-DE, Vita3K and the Flatpaks emukeep does not know

## Phase 9: every emulator complete, several pads

Fixes (done):

- [x] #140 read the `config.yml` a new RPCS3 writes
- [x] #142 extend the Dolphin version tables to 2612
- [x] #154 extend the Azahar and Ryubing version tables to the current releases

Rules for the code (done):

- [x] #170 enforce rules of the `ddd-backend-rust` skill with checks, and remove them from it
- [x] #186 test `apply` across combinations and orders of settings for every emulator
- [x] #190 remove every code comment, and keep the reasons in the docs

Bugs, next, in this order:

- [x] #181 the first `apply` fails and is undone for an Eden game with both a layout and a native entry
- [x] #180 a controller layout for one game probably gives that game Eden's keyboard controls
- [ ] #187 a game's own native entry loses to that game's controller layout
- [ ] #188 a native entry on a key the hotkeys write is replaced without a refusal
- [ ] #184 a helper command's output that could not be read to its end is taken as complete
- [ ] #146 swapped face buttons on Nintendo-type pads in emulators that read SDL2
- [ ] #176 `apply` reports Azahar's default `graphics_api` as written again after each run of Azahar

Found while removing the comments. #192 was reproduced and is fixed. The other bugs were read
in the code, and none was seen happening. Their place in the order above is not decided:

- [x] #192 a PS4 update import can delete the only copy of a download left by a killed run
- [ ] #193 with identical pads, the `pads` fix may pick another player's pad
- [ ] #194 the Azahar layout may write button numbers that Azahar reads as raw joystick numbers
- [ ] #195 restoring after a failed scratch redirect replaces a symlinked config with a regular file
- [ ] #196 `SteamVirtualGamepadInfo` is not in the pad cache key, although SDL reads it
- [ ] #197 two RetroArch readers disagree on which of a repeated key counts
- [ ] #198 `apply` asks for a RetroArch resolution to be set by hand that is then refused at load
- [ ] #199 four docs are out of date: layouts, glossary, launch and research page 52

Found or asked for while fixing #192, all in `import`. Their place is not decided either:

- [ ] #201 a game import killed before its ES-DE entry is written leaves the game unlisted
- [ ] #204 two leftovers of a killed run still end in a failure message
- [ ] #202 `emukeep import --dry-run`, a preview of what an import would do

Several pads (done):

- [x] #145 unplug player 2 again when only one pad is connected

Controller layouts for the emulators without one:

- [ ] #147 RPCS3, following the connected pad
- [ ] #148 PrimeHack, following the connected pad
- [ ] #149 PPSSPP and shadPS4, with their hotkeys

The other gaps in the README's emulator table:

- [ ] #152 `check-update` and `update` for RPCS3, shadPS4, PPSSPP and PrimeHack
- [ ] #153 update Eden's AppImage, for users who play on it; #49 does not wait for it
- [ ] #155 settings tables for Cemu, RPCS3, shadPS4, PPSSPP and PrimeHack
- [ ] #156 per-game settings and `prune` for RPCS3 and shadPS4
- [ ] #157 import Switch updates and DLC for Ryubing

Checks on real emulators:

- [ ] #144 cover RPCS3, shadPS4 and PrimeHack in `make check-real`
- [ ] #158 check `launch`, `pads`, `check-update`, `update` and `prune`, not only `doctor` and `apply`

**Done when** the README's emulator table has no gap left that a ticket here names.

## Phase 10: releases that follow the emulators

- [ ] #160 release emukeep automatically
- [ ] #161 set up Renovate for the project's own dependencies
- [ ] #162 have Renovate open a pull request when a supported emulator releases a new version
- [ ] #163 check that version on its pull request before emukeep claims to support it

**Done when** a new emulator version leads to a new emukeep release.

## After v1

- Native recomps (#164), and #150, repacking Switch XCIs as NSPs, which only they need.

## Open outside the tickets

Listed under "Not yet specified" on map #1: retargeting Steam ROM Manager shortcuts. #159, the
checks on a real Steam Deck, waits for a Deck at hand and does not hold v1 back.
