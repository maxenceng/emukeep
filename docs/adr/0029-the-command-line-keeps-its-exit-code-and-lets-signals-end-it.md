# 29. The command line keeps its exit code, and lets signals end it unless a command must clean up

Status: accepted

## Context

`emukeep` is run by ES-DE, by timers and in shell pipelines. Scripts read its exit code and its JSON,
and `launch` hands its process over to an emulator. Paths are relative to `emukeep`'s `src`, unless
another crate is named.

## Decision

- **A closed stdout or stderr does not change the exit code.** Reports are written with
  `write_all` and the error is ignored, so `emukeep doctor | head` exits with the report's code.
  `println!` would panic instead.
- **The `--json` layouts carry a `SCHEMA_VERSION`**, raised when a field changes meaning or goes
  away (`emukeep-core` `update/report`, `apply/render.rs`, `apply/prune/render.rs`,
  `doctor/render`).
- **A usage error keeps clap's exit 2, except under `check-update`**, where 2 means inconclusive
  ([ADR 1](0001-check-update-exit-3.md); `main.rs`, `usage_error`).
- **`launch` exits 130 when it is stopped before the emulator starts**, as a shell reports SIGINT
  (`launch/mod.rs`).
- **Signals are caught only for as long as something must be cleaned up**
  (`emukeep-core` `update/system/signals.rs`, `Passing`). A first run in `apply` or `launch` catches
  them, and otherwise they end the process. A handler cannot be set back to what it was, so one pair
  stays for the process, with a flag for which effect applies. SIGHUP is a stop unless it is ignored
  (`nohup`), as catching it would undo that.
- **`launch` hands SIGINT and SIGTERM back before it supervises an emulator**
  (`hand_back_signals`), or they would never be passed on to it.
- **`launch` drops the adapter registry before it starts the emulator.** A process that hands itself
  over by `exec` runs no destructor, so what the registry unpacked would stay in the temp dir
  (`launch/mod.rs`, `run`).
- **`launch` reads an AppImage's version once**, not once per step that lists installs, to stay
  within its time before the start (`launch/mod.rs`, `registry`).
- **A costly check runs only when a command asks for it.** Loading SDL3 may start a Flatpak's
  sandbox, and the probe tools run programs and ask GitHub (`main.rs`, `Look`). A scheduled update
  that is not due and `--install-timer` run no checks (`promotion.rs`, `run`).
- **An `EMUKEEP_PROFILE` that is not UTF-8 is refused like an unknown profile**, not read as unset.
  An empty one forces nothing (`display.rs`, `forced`).
- **SIGHUP is caught but never handed back,** as nobody passes it on to the emulator
  (`update/system/signals.rs`).

## Consequences

- `EMUKEEP_SYSFS` and `EMUKEEP_DEV_INPUT` point display detection and the quit combo at another
  `/sys` and `/dev/input`. They exist so that tests of the binary never read the machine's own
  hardware or pads (`display.rs`).
