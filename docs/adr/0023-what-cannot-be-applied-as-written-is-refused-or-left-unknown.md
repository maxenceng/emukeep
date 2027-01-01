# 23. What cannot be applied as written is refused or left unknown, never guessed

Status: accepted

## Context

emukeep writes the intent into the user's emulator configs. A value picked between two inputs, or
for a display it did not detect, would be written as if the user had asked for it.

## Decision

- **The intent loads whole or reports every problem** in one run. Only `intent::load` builds an
  `Intent`, so one never holds a refused conflict.
- **A problem is not echoed by the checks across files.** A file with a TOML syntax error gives
  only its syntax errors. A target whose emulator file was refused, or a generic file in a refused
  `[paths]` entry, is not reported again by the entries that name it (`intent/load`).
- **Emulator files are read first**, as they declare the generic targets the other files may name.
- **A key has one owner across all display profiles**, even two profiles that never apply
  together: every profile's semantic keys count against every global and profile
  native entry of the target (`intent/load/checks.rs`). A game's entry may set the same key and wins;
  [ADR 15](0015-a-native-entry-wins-on-a-plug-key.md) has the plug keys. An `enable` preset category that a profile also chooses is compared
  ignoring ASCII case, as a pack's author may write it either way.
- **A placed file must resolve inside `files/`.** The path is canonicalised, so a symlink under
  `files/` cannot reach outside it (`intent/load/emulators.rs`).
- **Without `HOME`, a `~` path is refused by the files check,** as it expands to a relative one. So
  `host()` in `crates/emukeep/src/main.rs` takes an empty home and does not fail itself.
- **A layout is refused when no target of the intent renders its system**, as nothing would write
  it. An emulator file that was refused still counts as declared.
- **A Steam Deck outside gamescope has an unknown device, not `desktop`.** Only gamescope says
  whether it is handheld or docked, and Desktop Mode can be either (`display/read.rs`).
- **`default` is the fallback, tried last wherever it sits, and its own `match` table is not
  read** (`display/matching.rs`, `match_profile`). A rule that fails settles a profile, whatever
  inputs are unknown.
- **Absent players are listed for every system at once** (`LayoutPlan::absent`). An adapter reads
  them through `adapters/player_slot`, which returns none for a system with no layout.
- **A layout's game id is refused only when no emulator that renders the system would take it.** Two
  emulators can render one system, and the id may be in the other's form: the one that does not take it
  leaves that game alone (`adapters/registry.rs` `layout_game_id_problem`, `game_id_problem`).
- **Every display profile owns Eden's docked flag, even one that leaves it unset.** Unset, the flag follows
  the device and the Switch layouts follow it, so a native entry beside it would let the file and the
  controller type disagree.

## Consequences

One bad line stops `apply` for every target. Two profiles cannot give one key to a semantic entry
in one and a native entry in the other, even when they could never both apply.
