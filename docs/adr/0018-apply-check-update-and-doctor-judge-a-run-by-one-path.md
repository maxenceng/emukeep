# 18. apply, check-update and doctor judge a run by one path, and guess nothing

Status: accepted

## Context

`apply` writes the intent, `check-update` probes a new build with it and `doctor` reports what would
be refused. Rules written three times would drift apart. Most emulators rewrite their config when
they exit, and a target written in part is harder to reason about than one refused. Version tables
cover only releases whose source was read.

## Decision

- **`apply` and `check-update` stage by the same code** (`stage_global` and `stage_game` in
  `adapters/native_stage.rs`), so a rule an adapter adds reaches what is written and what is probed.
  `stage_for_probe` also runs `check_entries` and `check_run`: a probe of a config `apply` would not
  write is no probe. Profile entries are machine-specific and left to `apply`.
- **`apply` and `doctor` refuse in the same words** (`Adapter::check_entries`,
  `VersionTables::refusal`).
- **One refusal refuses the whole target** (`translate_entries`, `stage_entries`). Adapters only
  stage in memory, so a caller that saves only on success never writes part of one
  ([ADR 27](0027-apply-stages-in-memory-and-puts-back-every-file-when-a-write-fails.md) has what
  `apply` does around the save, links and refusals of a running target included).
- **A run is judged once everything is staged** (`Adapter::check_run`), so a rule that ties one game's
  file to another's does not depend on the order games were staged in. Such a rule reads the staged
  text first and the disk only for a file the run does not stage, and so judges what is about to be
  written. A file staged more than once is saved in staging order, so the last copy wins
  (`Run::staged` in `adapters/adapter/staged.rs`).
- **Two inputs for one destination are refused**, not resolved by order: a key and its mirrored twin
  both set, or two different content files for one place. What a game inherits from the global entries
  is staged before its own entries, which win.
- **A display profile becomes ordinary native entries** (`Adapter::display_entries`,
  `adapters/display.rs`), so enum names, renames, per-game inheritance and the read-back work as for
  any entry. With no known largest multiplier, for a version unread or newer than every range, no
  resolution is written. With the device unknown a Switch target counts from the docked 1080 lines:
  that gives the smaller multiplier, which a handheld Deck still runs.
- **A range of names, renames or multiplier caps ends at the first release nobody has read.** A later
  bound would take releases unread. A row for something that stays true once it happened has no
  `until`: a dropped key, an ability, reading compressed games, the newest SDL version and the newest
  id form. The exception is a DuckStation rename or scale row, which has none either: a build is made of
  every commit, with no release series to stop at, and a table ending at the last build read would
  refuse the key on a newer build the next day.
- **Each question about an unknown version takes its own safe side.** Names are refused
  ([glossary](../glossary.md), version table). An ability or reading compressed games is taken as
  absent: the step it would save then runs, which works on every build, while a build that cannot read
  a file would be handed one it cannot open. SDL takes the newest row (`VersionTables::sdl`): SDL
  moves forward, and the newest hints are the likelier to hold for a later build.
- **An adapter that cannot do something says so** (`Unsupported`), never a quiet default.
  `Adapter::flatpak_app` has no default implementation: one left out would let an update no probe has
  seen through. `version_scheme` comes from the shipped table, so the two cannot disagree.
- **Not running is said only when every way given was listed and none found it** (`run_state` in
  `adapters/process.rs`). Linux cuts a command name at 15 bytes, so a longer declared name also matches
  its first 15. An AppImage's command name does not name it, so it is told by the executable it runs,
  and a process list that cannot give executables is an error, not an idle target.
- **A file is replaced through a sibling renamed over it** (`write_file` in `adapters/stage.rs`), so a
  crash leaves the old file or the new one, and the file keeps its permissions.

## Consequences

- A new release of an emulator is refused names, renamed keys and resolution caps until its source is
  read and its ranges extended.
- A change to one DuckStation rename after the last build read is not known until its table says so.
- A new emulator that renders layouts is added to `LAYOUT_TARGETS` as well as to `NAMED`
  (`adapters/registry.rs`).
- A test uses a catalog in which no emulator renders any layout, as the lists of which adapter renders which
  system could drift apart (`tests/intent_layout_targets.rs`, `NoRenderers`).
