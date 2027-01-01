# 22. A launch keeps to a time budget, and closes an emulator the gentlest way first

Status: accepted

## Context

`emukeep launch` runs between the user's button press and the game. What it does is in
[the launch docs](../launch.md). Cemu and Azahar have no controller quit hotkey, and they lose
what they save on exit when a signal ends them
([research](../research/3-config-write-timing-and-graceful-close.md)).

## Decision

- **Only a running emulator and nothing to start refuse a launch.** A process list that cannot be
  read is not a refusal: `apply` does not write without being sure, and the emulator still starts
  (`launch/run.rs`, `Running::CannotTell`).
- **The parent starts the emulator in a process group of its own** and sends SIGTERM, SIGINT and
  SIGKILL to the group, so they reach what the emulator started. It exits with the emulator's
  code, or 128 plus the signal (`launch/parent.rs`, `supervise`).
- **Closing asks the window, then SIGTERM, then SIGKILL**, 4 s apart (`launch/close.rs`,
  `GRACE`). With no window to ask, SIGTERM goes at once. SIGKILL skips what the emulator saves.
- **A window is the emulator's by the host pid of its X client**, over the emulator's whole
  process tree. `_NET_WM_PID` is used only when the server gives no client pid, as a Flatpak app
  reports its sandbox pid (`x11.rs`, `owned`).
- **The quit combo reads evdev, not SDL**, so it works where SDL3 does not load. Share and Options
  must be held 0.6 s on one pad (`launch/combo.rs`, `HOLD`). Only a node with both buttons is read
  (`launch/evdev.rs`).
- **A hook runs in a process group of its own**, so the 30 s limit stops what it started too. Its
  input is empty and its output is dropped (`launch/hook.rs`).
- **A pad listing in a Flatpak's sandbox ends 600 ms after the command began**
  (`launch/run.rs`, `SANDBOX_LISTING_ENDS`). The work before the start is at most 1 s there. A
  real listing took about 200 ms on a desktop (observed), so the limit is about three times that.
  The rest of the second is for what follows, including the host's libSDL3 tried in its place.
  Commands other than `launch` give the sandbox 60 s.

## Consequences

A slower sandbox costs the launch the steps that need the pads, not the game.
`tests/launch_parent_signals.rs` is a test binary of its own: its signal goes to the whole process,
so it must not share one with another test that waits on a launch.
