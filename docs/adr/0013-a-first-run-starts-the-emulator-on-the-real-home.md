# 13. A first run starts the emulator on the real home, and leaves nothing when it fails

Status: accepted

## Context

An emulator that is installed and was never run has no config, so `apply` had nothing to write the
intent into. #76 has `apply` start it once. Its *Model decision* planned to reuse each adapter's
probe recipe, seeds included, and to stage and unset the seeds as `apply` stages everything else.
Building it changed both, and review settled what `launch` and `update` do. This record replaces that
section where the two differ.

Observed on never-run installs of eight emulators, on decoy homes:

- PCSX2 and DuckStation fill in their defaults only when the config file does not exist. Seeded,
  PCSX2 saved 94 bytes instead of 13,039, and DuckStation wrote no pad bindings.
- With the probe's null drivers and no display, RetroArch exited 1 and wrote nothing.
- Without its seeds, Azahar did not close and was killed at the cap, and Cemu took 18.8 s instead of
  4.2 s.

## Decision

- **The emulator writes its own defaults; emukeep does not.** A config made only of the intent's keys
  would lack the defaults an emulator writes just once. So the install's own command runs on the
  user's real home, with no scratch and no redirect.
- **An adapter states a first-run recipe apart from its probe recipe**
  (`Adapter::first_run_recipe`). It is the probe recipe unless the adapter says otherwise: PCSX2,
  DuckStation and RetroArch start in the nested display with no seeds.
- **Seeds are written and removed through the codecs, not through staging.** Staging edits a file
  that exists, and here there is none yet. The seeded keys are removed after the close, and staging
  then writes what the intent says of them.
- **`apply` declares a `FirstRun` port and the CLI implements it** with `update`'s probe runner, so
  `apply` names no `update` type.
- **A run that fails or is stopped leaves no config.** A half-made one would make the next `apply`
  take the emulator for one already run. Only files that did not exist before the run are removed,
  and the folders it made only when empty. A link that leads nowhere counts as a config: it is the
  user's.
- **No window of a first run may reach the user's desktop.** In the nested display the child gets a Wayland
  socket that does not exist, Qt and GTK are kept to X11, a Flatpak gets
  `--nosocket=wayland --socket=x11`, and a program gets no session bus (`first_run/launch.rs` in the CLI).
- **A Flatpak's first run ends only when Flatpak no longer lists the app** (`gone` in `first_run/mod.rs`).
  It stays listed for most of a second after it ends, and the next step would take the target for running.
- **One pair of signal handlers covers a first run from its seeds to its clean-up**
  (`FirstRun::guarded`), as a signal that ended emukeep in the middle would leave the seeds as a config.
- **`launch` does not repeat a first run that failed.** It would hold up every game for up to 60 s.
  The failure is kept in `first-run-failed/<target>` in the state folder; `apply` tries again, and it
  is forgotten once the target has a config. A stop is not remembered, nor is a missing gamescope,
  which is answered at once.
- **`update` leaves an emulator with no config alone.** Its probe needs a config to copy, so without
  one it can only be inconclusive, and a first run made after a promotion would replace files that
  the config backup does not hold.
- **A Flatpak list that cannot be read ends that wait.** It says nothing either way, and the program has
  ended. Elsewhere an unreadable list is never taken for "not running" (`gone`).
- **A failure record that cannot be removed is not reported,** as it only matters if the config goes away
  again (`Runner::forget` in `first_run/mod.rs`).
- **What cannot be worked out counts as something to write.** When the display entries or the layout plan of
  a target that was never run are refused, the first run still goes ahead and staging then gives the reason
  (`apply/first_run/need.rs`, `apply/layouts.rs` `write_in`).
- **Whether the layouts write anything is asked last,** and only of an install whose config is missing, as
  answering it may list the pads (`needed` in `apply/first_run/need.rs`).
- **The installs are looked for again after a first run,** as what it wrote may say where the target keeps
  its files (`apply/target.rs`).

## Consequences

- Merging the two recipes again, or seeding PCSX2 or DuckStation, loses their defaults without an
  error.
- A first run creates the folders whose absence makes Azahar and Eden offer to import another
  emulator's data, so they no longer offer it. [The first run page](../first-run.md) says so.
- Not observed on a Steam Deck.

## Amended: a generic target may write only as it closes

This record first said that a generic target which writes its files only when it closes reaches the
cap and is refused. PPSSPP, the generic target the docs give as the example, is one: on a decoy home
its 2.0.2 Flatpak wrote no `ppsspp.ini` in 60 s, and wrote it when it was closed. When a generic
target writes is not known beforehand, so it is now watched for 20 s, closed at the write or at the
end of the watch, and judged by the files there afterwards. `WriteMoment::MaybeAtStart` says so, and
is the same moment as a probed build that writes at its start only to migrate its config. The 60 s
cap stands. `make check-real` runs this for real, with the eight emulators that have a first run of
their own.
