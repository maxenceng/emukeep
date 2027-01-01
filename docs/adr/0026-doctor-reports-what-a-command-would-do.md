# 26. doctor reports what a command would do, and asks nothing for a feature that is not used

Status: accepted

## Context

`doctor` prints every check, and each command gates on the checks of its own feature. A check that
is stricter than its command stops work that would succeed, and one that repeats the command says
each thing twice. Paths are relative to `crates/emukeep-core/src`. Saved from the code's comments
(#190).

## Decision

- **What an adapter only warns of is listed under a ready check.** `apply` prints those warnings
  itself and would print them twice if the check were a warning. What it refuses is a missing check
  (`doctor/targets.rs` `entries_check`).
- **An unknown display input warns; only a forced profile the intent lacks is missing.** `apply` and
  `launch` go on with `default` when an input is unknown (`doctor/display.rs` `check`).
- **A missing config that a first run makes is judged as `apply` would.** The pads are not listed, so
  a layout the intent asks for counts as written. When only a layout asks for the run, a run that
  cannot be made is a warning, not missing, as `apply` needs none with no pad connected
  (`doctor/first_run.rs` `FirstRun`, `doctor/targets.rs` `files_check`).
- **A feature the intent and the machine do not use has no checks and asks the machine nothing.** So
  a command that is not about `check-update` reaches no network. `pads` is always used, as AutoMap
  can undo its fixes whatever targets the intent names (`doctor/update.rs` `UpdateTools`,
  `doctor/mod.rs` `examine`).
- **A runtime needs free room of three times its download,** about what it takes once installed
  (`doctor/update.rs` `RUNTIME_ROOM`).
- **`ImportTools::rpcs3_version` has no default.** A test double that forgot it would start the
  real program (`doctor/import.rs`).
- **A first run that writes an install's main config is taken to write the rest of its files,** so none of
  them is reported as missing (`doctor/first_run.rs` `makes`).

## Consequences

A ready check may carry warnings, so a reader of `--json` cannot take `ready` for "nothing to say".
