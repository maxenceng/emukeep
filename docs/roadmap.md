# Roadmap

How to get from the design (map [#1](https://github.com/maxenceng/emukeep/issues/1)) to a
v1 that replaces emuscripts. Every build ticket is a **draft**: run `/ticket refine <n>`
(acceptance criteria) before `/ticket start <n>`. Dependencies are set on the issues, so a
ticket's "blocked by" list is the source of truth; this page is the reading order.

## Where things stand

- Design decisions #2–#25: closed.
- Import and multi-disc: research #52 and #53 running, then decisions #56 (what a public repo
  can safely carry), #54 (`import`) and #55 (multi-disc). Their build tickets are added after.
- Build tickets #26–#50: drafts.

## Phase 0: finish the import design

- [ ] #52 research: how each system's game, update and DLC is installed
- [ ] #53 research: multi-disc handling per system and frontend
- [ ] #56 which import features a public repo can carry safely (scope call for the author)
- [ ] #54 how `emukeep import` works
- [ ] #55 how multi-disc merging works
- [ ] add the import build tickets to phase 7

## Phase 1: foundation

- [ ] #26 Rust project, CI and release build
- [ ] #28 config codecs that round-trip byte-identically
- [ ] #27 load and validate the intent dir
- [ ] #29 adapter trait, version data tables, generic file adapter

**Done when** an intent dir loads, and every codec round-trips the fixture configs unchanged.

## Phase 2: first win, settings survive a reset

- [ ] #30 Dolphin, #34 PCSX2, #35 DuckStation adapters (simplest formats)
- [ ] #39 `emukeep apply`
- [ ] #38 EmuDeck and ES-DE frontend adapters

**Done when** `apply` replaces `install.sh --configure` for these emulators and the configs it
touches diff clean against today's.

## Phase 3: remaining emulators

- [ ] #31 Eden · #32 Cemu · #33 Azahar · #36 RetroArch · #37 Ryubing (any order)

## Phase 4: controllers

- [ ] #40 SDL3 layer and physical pad identity
- [ ] #41 `emukeep pads`
- [ ] #43 controller layouts and hotkey sets

**Done when** padmode.py and controller_ds4.py can be deleted.

## Phase 5: display and launch

- [ ] #42 display detection and profile matching
- [ ] #44 `emukeep launch`

**Done when** ES-DE launches every emulator through `emukeep launch` and the `*-run.sh`
scripts and padquit can be deleted.

## Phase 6: updates

- [ ] #45 `check-update` probe engine
- [ ] #46 Flatpak candidates
- [ ] #47 `emukeep update` and rollback

**Done when** emu-update.sh and its timer can be deleted. Needs phases 2–3, not 4–5.

## Phase 7: import and multi-disc

- [ ] build tickets from phase 0

**Done when** emu_import.py, m3u_merge.py and ps3_install_pkgs.sh can be deleted.

## Phase 8: finish

- [ ] #48 `emukeep prune`
- [ ] #49 port the author's emuscripts setup to an intent dir and retire its scripts
- [ ] #50 README support table and user docs

## Open outside the tickets

Listed under "Not yet specified" on map #1: checks on a real Steam Deck, retargeting Steam ROM
Manager shortcuts, and what "v1 done" means for a release.
