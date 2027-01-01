# 32. The real-emulator check starts emulators only on proved decoy homes

Status: accepted

## Context

`make check-real` (`scripts/check-real-emulators.sh`) starts the emulators installed on a machine,
to see that `doctor` and `apply` work on a real first run
([ADR 13](0013-a-first-run-starts-the-emulator-on-the-real-home.md)). It runs on a machine whose
emulator folders hold the user's settings and saves.

## Decision

- **Each target gets a decoy home where it was never run,** and the check expects: `doctor` says
  `apply` will start it once, `apply --dry-run` creates nothing, `apply` starts it and writes a
  one-key intent, and a second `apply` changes nothing.
- **The intent's value is one the emulator does not write by itself,** so the key must be listed in
  the changes. The keys emukeep seeds for the first start must be gone afterwards.
- **A Flatpak's sandbox is proved before its emulator is started.** A file is written from inside
  the sandbox and must land in the decoy's `.var/app`. One that lands in the real home is removed and
  the emulator is not started. Whether a target needs this is asked of emukeep's own plan (the paths
  of `apply --dry-run`), so no Flatpak it would start is missed. Flatpak lists an app for most of a
  second after it has ended, so the check waits for that.
- **The real emulator folders are listed before and after,** by path, size and modification time.
  Any difference fails the check. That detects a leak, it does not undo one.
- **AppImages and unpacked builds are copied into the decoy, not linked,** else a folder beside one,
  such as a portable one, would be the decoy's too. A `portable` folder and a `Config.json` are
  removed from a copied Ryubing folder.
- **A target that already runs refuses the whole run,** and nothing is started.
- **Only what the check started is stopped.** Each target runs in a process group of its own, and
  what is left is found by the decoy `HOME` in its environment, never by name.
- **The script is read whole before any of it runs** (its body is one `{ }` block), so an edit made
  during a run cannot change that run.
- **It is run by hand, not in `verify` or `ci`.** `make check-real-test` shows it passing and failing
  on stand-ins, through `EMUKEEP_BIN`. Its cases run at the same time, but for the one whose stand-in
  the others would see running.
- **The real folders are listed with a slash at the end of the path,** as `find` does not go into a folder
  that is a link without it, and a leak there would go unseen.
- **An `apply` may take 180 s,** as it starts each build a target has once, at most 60 s each (`APPLY_CAP`).
- **The Ctrl-C case of `make check-real-test` starts the check with `env --default-signal=INT`.** A job
  started in the background has SIGINT ignored, which a terminal's has not.

## Consequences

- Targets are `cemu azahar eden dolphin pcsx2 duckstation retroarch ryubing ppsspp`, all when none
  is named. One that is not installed is skipped, or fails when it was named.
- `target=/path` names an AppImage, or Ryubing's unpacked `publish` folder. No Flatpak or
  `~/Applications` build of that target is then used. Dolphin takes no path.
- Every build a target has is checked, but Ryubing's Flatpak, which has no first run, and PPSSPP's
  when it has an AppImage too, as its intent names one build.
- Exit 0 when all that ran passed, 1 on a failure or when nothing ran, 2 on a wrong argument, 130
  when stopped.
- RPCS3, shadPS4 and PrimeHack are not covered.
