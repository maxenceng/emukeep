# 28. A probe and an update never take an unknown for a yes

Status: accepted

## Context

[ADRs 1](0001-check-update-exit-3.md) to [4](0004-update-promotes-only-a-probed-build.md) and
[14](0014-other-flatpaks-are-listed-for-the-users-own-timer.md) say what `check-update` and `update`
decide. The choices below are in the probe and the promotion themselves. Each one looks removable to
someone who does not know what it guards. Paths are relative to `emukeep-core`'s `src`.

## Decision

- **Only host pids are matched, and SIGTERM goes to the emulator itself**
  (`update/system/launcher.rs`). A shell writes its pid and `DISPLAY` and then `exec`s the build, so
  the pid is the build's. For a Flatpak it goes to the processes below the sandbox's `child-pid`,
  never to that pid (bwrap) nor to what `flatpak run` became. With no instance found, nothing is
  signalled and the close ends in a kill.
- **A write counts when a file is closed after writing or renamed into place, never when it is
  created** (`update/system/watcher.rs`), as a build closed at that moment would leave it cut short.
  Only the config files count, so a log written first does not end the wait. The watch starts before
  the build does.
- **The waits are for what a build is doing** (`update/run/mod.rs`). `SETTLE` lets a build with no
  window load its config. `AFTER_WINDOW` lets a window take a close request, since one sent the
  moment it maps can be lost. Closing goes from the window's close request to SIGTERM to a kill, and
  a killed build did not save, so the probe cannot tell. Every wait counts from the build's start, so
  copying the config or asking a sandbox takes no time from the build.
- **The install a build is compared with** is the one in the installation a Flathub candidate was
  pulled into, else one of the build's kind, else the only one. Several with different files are
  inconclusive (`update/check.rs`, `choose`).
- **The judge asks the candidate's tables before it compares values** (`update/judge`). A key the
  candidate calls something else is *renamed* even if the file still holds the old key, as the build
  no longer reads it. A dropped one is *dropped*. An equal value is then looked up by name, since the
  same stored value may mean something else. A name the intent wrote is what it meant, even when the
  installed version's table cannot be asked.
- **The user's files are compared and put back from raw bytes, and unreadable is never unchanged or
  missing** (`update/scratch/guard.rs`). A probe that could not be undone is not started. A path the
  probe was given is followed when it is a link. A link to a folder found inside a folder is kept as
  a link and not followed, so its target is not taken as files the build added.
- **Signals are caught before anything is fetched**, so a pull or a checkout stopped by Ctrl-C or
  SIGTERM ends cleanly. A probe that cannot catch them is not started.
- **An install that cannot be probed is refused before anything is downloaded**
  (`update/candidate/flathub.rs`). A checkout folder is emptied before use, so its name must be a
  commit id, and a killed run's checkout is never handed to a probe.
- **Never and not now are different refusals** (`update/promote/followed.rs`, `Refusal`). *Never*
  lets the user's own timer update a Flatpak. *Not now* (nothing found, a commit that cannot be
  read, an install that went away since it was found) may be an install emukeep promotes, so it is
  withheld.
- **A target that `apply` cannot stage is not updated**, as `apply` would refuse it after the
  promotion (`emukeep` `promotion.rs`, `followed`).
- **Nothing is promoted that could not be recorded.** `installed.toml` that is there but cannot be
  read is an error, never taken as empty and written over (`update/promote/installed.rs`). A rolling
  tag or a Flatpak cannot be told apart from its file, so the record is what says which build is
  there.
- **What updates itself is never written**, so whether it runs is not asked
  (`update/promote/run.rs`).
- **The user's folders are replaced in a copied config longest first,** so a folder inside another is
  rewritten as itself (`update/scratch/layout.rs` `Layout::new`).
- **A link that leads nowhere reads as missing,** both when the user's files are taken and when they are
  compared (`update/scratch/guard.rs`).
- **A probe that ends in any way leaves nothing of the build running:** dropping it kills its process group
  (`update/system/launcher.rs`).
- **An interrupted wait for a file counts as a wait that ended,** and the caller looks again
  (`update/system/watcher.rs`).
- **The folder that held a checkout or a scratch goes with its last one.** It is removed only when empty, so
  a release's download or another probe's scratch keeps it (`update/candidate/flathub.rs`,
  `update/check.rs`).
- **A candidate cache that cannot be written is no failure,** as the next run is only slower
  (`update/candidate/fetch.rs`).
- **`--version` gets 10 s although it does no work,** which leaves room for a cold start off a slow disk
  (`update/system/tools.rs` `VERSION_WAIT`).
- **A helper's output is read for at least 100 ms after it ended,** so one that ended just inside its limit
  is still heard (`capped.rs` `DRAIN_GRACE`).

## Consequences

- A `--candidate` probe of a program asks for one release and downloads one file, so the GitHub budget `doctor`
  reports only has to be above a few requests.
- The state files are TOML tables of string fields only. Anything else in them is an error
  (`update/promote/flat_toml.rs`).
