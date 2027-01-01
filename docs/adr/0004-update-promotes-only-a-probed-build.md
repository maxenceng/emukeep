# 4. `update` promotes only a probed build, and puts everything back when a step fails

Status: accepted

## Context

`emukeep update` replaces emu-update.sh. The order of a run and its state files were decided in
#25: candidate, verify, `check-update`, config backup, promotion, `apply`, record, then a rollback
store, `installed.toml` and a weekly timer. Building it (#47) settled the details below. Each could
be reversed by someone who does not know why it was chosen.

Measured on 2026-12-24 (Arch, Flatpak 1.18.6, polkit with Arch's Flatpak rules): `pkcheck --action-id
org.freedesktop.Flatpak.app-update` returns 0 (authorised) both from an active local session and
from a `systemd-run --user` service while that session is active. polkit judges a process outside
any session by the user's display session, so the timer can update a system Flatpak whenever the
user is logged in locally and active. `allow_active=yes` with `auth_admin` otherwise
([research 16](../research/16-flatpak-runtimes-polkit-steamos.md)) means it cannot when they are
not.

## Decision

- **The order lives in the `update` context, and other contexts are reached through a port.**
  `update_all` decides the order and what each failure does. The steps that belong to other
  contexts (which install is followed, whether it runs, the doctor's checks, the fetch and probe,
  `apply`) are methods of an `UpdateSteps` trait that the CLI implements, as `launch` does with its
  `Steps`. So the whole run is tested with fakes, and `update` names no `apply` type.
- **Only an install that `check-update` can probe is updated.** That means an AppImage of an
  emulator with a release source, or a Flathub install. A tarball, native or portable install, a
  Flatpak from another remote, a generic target or a frontend is listed as not updated by emukeep.
  RPCS3 is left out despite #25, because nothing is promoted without a probe.
- **A program build is copied beside the install, then renamed onto its path.** The candidate is
  never moved, so the cache keeps it, and the rename is atomic whichever filesystem the cache is
  on. The previous build is hard-linked into the rollback store (or copied, across filesystems)
  before the rename. An install that is a symlink is refused: the link is the user's, and its
  target may belong to another install.
- **The copied build is synced to disk and made executable before the rename,** so the install's path
  never names a half-written or unrunnable file.
- **The candidate is the installed build when its sha256 (or commit) is the installed one's.** That
  is no update, and no probe runs. A rolling tag republished with new bytes (DuckStation's
  `latest`) is a new build even under the same tag.
- **The config backup covers what `apply` may write**: every logical file of the install, each
  per-game file the intent names, and what `apply` itself says it would write, staged as a dry run
  stages it (content files, and folders placed whole such as a graphic pack). The CLI asks `apply`
  for that plan and hands `update` the paths as values. The plan is staged against the build
  installed before the promotion, which is why the logical and per-game files are added
  whatever it says. A file or folder that was absent is recorded as absent, and restoring deletes
  it. A folder is put back whole, through a copy renamed into place. A link is kept a link: a
  config `apply` wrote through gets its bytes back through the link, and a link a placement
  replaced is made again. Each run has a folder named after its UTC time, and the last 8 runs are kept. The
  backup of a promotion is also copied into the rollback store, which pruning does not touch.
- **A downgrade is installed only with `--allow-downgrade`, without a probe, and only if a config
  backup from that version exists.** `check-update` refuses to probe a downgrade, so the backup of
  that version is what guards the config: the older build gets back the config it wrote itself,
  then `apply` runs. With no such backup the downgrade is refused, which is no update and not a
  failure.
- **A failure after the promotion puts both the build and the config back.** That covers a failed
  `apply`, and Ctrl-C or SIGTERM during the promotion or `apply`. An interruption also stops the
  run. A Flatpak deploy is not cut short by Ctrl-C: the run waits for it, then deploys the
  previous commit, because a deploy killed halfway would leave the installation in a state that
  cannot be described.
- **The rollback store never offers the build that is installed, and a failure never loses it.**
  A promotion keeps the build it replaces, its record and its config backup in a staging folder
  (`staging/<emulator>`), which replaces the rollback folder by a rename only once `apply` has
  succeeded. A failed promotion or `apply` deletes the staging folder and leaves the rollback to
  the last promotion that held, since that one is still a build the user may want back. A
  rollback empties the store, so a second rollback refuses rather than reinstalling the same build.
- **The build on disk wins over a stale record.** A software centre, a `flatpak update` or EmuDeck
  can replace a build without emukeep. When the installed record's sha256 or commit is not the
  build on disk, the record is replaced by that build (as `unknown`) before it is kept as the
  previous build, so a rollback puts back what was really there.
- **An interruption is checked before the promotion too, and an interrupted run is no good run.**
  An interrupted probe is inconclusive, which `--accept-inconclusive` would let through, so the run
  stops before anything is promoted. Emulators the run did not reach are listed as interrupted, and
  the run neither stamps the schedule nor exits 0: a shutdown that stops the timer does not push
  updates back a week.
- **An emulator whose processes cannot be listed is skipped like one that runs.** So is ES-DE: if
  the process list cannot be read, the run is postponed. A postponed run exits 0 and does not
  count for the schedule.
- **The schedule's stamp is a good run.** No emulator failed, and the run was not postponed. A run
  started by hand counts too, so updating by hand pushes the next scheduled run back a week, as
  emu-update.sh's `--force` did.
- **The installed record keeps the release tag and the version apart.** `version` is the
  adapter's scheme form (or `unknown`), `tag` the release it came from. Config backups are
  labelled with the scheme form only, which is what a downgrade looks them up by; one labelled
  `unknown` is never offered to a downgrade.
- **A build from before emukeep is matched only to the candidate's release.** A match there means
  the install is up to date and is recorded with that release; an install equal to an older
  release stays `unknown` until its first promotion rewrites the record. Matching any release
  would cost a GitHub call per emulator per run for a label.
- **A missing doctor check fails the emulator.** It can never update until the user acts, so the
  run is not good and the critical notification repeats daily, as every other command refuses on
  a missing check.
- **The polkit check asks polkit itself.** `doctor` runs `pkcheck` on its own process rather than
  guessing from session types, which is exactly the question `flatpak update --system` puts to the
  helper. The check appears only when a system-installation Flatpak target is installed.
- **What a run that was killed left is removed first,** and never mixed into the new one: a config backup
  folder of the same name (`promote/backup.rs`), the copied build `.<name>.emukeep-new`
  (`promote/program.rs`) and the staging folder (`promote/run.rs` `keep_previous`).
- **A link of the config that leads nowhere, and still does, is as it was,** so restoring leaves it
  (`promote/backup.rs` `put_file_back`).

## Consequences

- An unattended update of a system Flatpak fails while the user is not logged in locally and
  active (a lingering timer, SSH alone, or a switched-away session). It is reported, sends a
  critical notification, and the next daily timer tries again. A user install never asks polkit.
- `apply` writes for the new build's version only after the promotion. Admission was checked
  before, against the old build.
- emuscripts' recomp backup and release report are not replaced, because recomps are undecided.
