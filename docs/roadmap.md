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
- In progress: phase 8, finish. #48 `emukeep prune`, #70 layout refusal, #75 RPCS3 and
  shadPS4 patches, #76 the first run, #138 its check on real emulators and #50 the user docs are
  done; #140 (a new RPCS3's config), #142 (Dolphin 2612), #144 (three more emulators in the
  check on real ones) and #49 are drafts.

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

## Phase 8: finish

- [x] #48 `emukeep prune`
- [x] #70 refuse layouts for an emulated system no adapter knows
- [x] #75 enable RPCS3 and shadPS4 patches
- [x] #76 open emulators for configuration so their config files exist
- [ ] #49 port the author's emuscripts setup to an intent dir and retire its scripts
- [x] #50 README support table and user docs
- [x] #138 script the check on real emulators, on decoy homes
- [ ] #140 read the `config.yml` a new RPCS3 writes
- [ ] #142 extend the Dolphin version tables to 2612
- [ ] #144 cover RPCS3, shadPS4 and PrimeHack in `make check-real`

## Open outside the tickets

Listed under "Not yet specified" on map #1: checks on a real Steam Deck, retargeting Steam ROM
Manager shortcuts, and what "v1 done" means for a release.
