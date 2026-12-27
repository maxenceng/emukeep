# update and rollback

`emukeep update` puts the build of each emulator's channel in place, but only once
[check-update](check-update.md) has shown that build keeps your intent. Then it re-applies your
settings. It never calls EmuDeck's update or reset functions. `emukeep rollback <emulator>` puts
back the build an emulator had before its last update, with the config it had then.

```
emukeep update                  # every emulator the intent names
emukeep update cemu eden        # these two
emukeep update --install-timer  # a daily systemd user timer, acting once a week
emukeep rollback cemu
```

## What it updates

- The AppImage install of Cemu, Azahar, PCSX2, DuckStation and Ryubing, from the release of the
  channel `[update.<emulator>]` names (`stable` unless it says otherwise).
- A Flatpak installed from Flathub, from a commit of the branch it is installed on.

Any other install is listed as *not updated by emukeep*: a tarball, native or portable install, a
Flatpak from another remote, a target with no probe (RPCS3, shadPS4, a generic target) or a frontend (ES-DE). An update
needs a probe first, and these installs have none. An emulator with no config yet is listed there
too, as a probe needs one: run `emukeep apply` first, which makes its [first run](first-run.md).

## What a run does, per emulator

1. Skips the emulator when it runs, or when the processes cannot be listed. While ES-DE runs, the
   whole run is postponed.
2. Checks what `update` needs, as `emukeep doctor` reports it.
3. Fetches the candidate and verifies it, by the sha256 the GitHub release publishes, or by its
   size for Ryubing, which publishes none. A Flatpak candidate is pulled without being deployed.
   A source that cannot be reached, or a download that does not verify, is a failure.
4. Stops if the candidate is the installed build (the same file, or the same commit).
5. Runs `check-update` on it. If an entry would not be kept (exit 1), the emulator is held back,
   and a notification names the keys. If the probe could not tell (exit 2), the emulator is held
   back unless you give `--accept-inconclusive`. If the probe refused (exit 3), there is no
   update. None of these is a failure.
6. Backs up what `apply` may write: the emulator's logical files, the per-game files your intent
   names, and the content files and folders (graphic packs, mods) `apply` would place. Each run's backups go under `~/.local/state/emukeep/backups/<run>/`, and the last
   8 runs are kept.
7. Promotes the candidate. For an AppImage, the candidate is copied next to the install and
   renamed onto its path, in one rename. Launchers and `.desktop` files still point at the same
   path and are not touched. For a Flatpak, emukeep runs `flatpak update --commit=<probed commit>`
   in the app's own installation. The build it replaces is kept under
   `~/.local/state/emukeep/rollback/<emulator>/`, with that run's config backup, once `apply`
   has succeeded; until then the rollback to the last update that held stays where it is.
8. Runs `apply` for the emulator. If `apply` fails, or Ctrl-C or SIGTERM comes during the
   promotion or `apply`, the previous build and the config backup are put back.
9. Records the new build in `~/.local/state/emukeep/installed.toml`: its tag, sha256 (or commit),
   source and date. A build that was there before emukeep is recorded as `unknown` with its hash.

One emulator's failure does not stop the others. If any emulator failed, a critical
notification lists the failures and the command exits 1. Otherwise, if something was updated, one
notification lists what. Notifications go through `notify-send`. Without it, `doctor` warns, and
updates still run.

## Downgrades

A candidate older than the installed build (a channel pin, say) is refused. With
`--allow-downgrade` it is installed without a probe, and emukeep restores the config backup taken
while the emulator had that version, so the older build gets the config it wrote itself. If no
such backup is left, the downgrade is refused.

## Rollback

`emukeep rollback <emulator>` puts back the kept build (for a Flatpak, it deploys the previous
commit) and the config backup taken before the last promotion. The rollback store is then
emptied. With no previous build kept, or while the emulator runs, nothing changes.

## The timer

`emukeep update --install-timer` writes `emukeep-update.service` and `emukeep-update.timer` into
`~/.config/systemd/user/` and enables the timer. It runs `emukeep update --scheduled` every day,
and that run acts only when the last good run is 7 days old or more. A good run is one where no
emulator failed: an emulator held back by `check-update` does not count as a failure, and a run
postponed while ES-DE runs does not count at all.

A Flatpak in the system installation is updated through polkit. Polkit allows that with no
prompt in an active local session, and also from the timer while your session is active (this
was measured on Arch with Flatpak 1.18). Otherwise it asks for a password, which an unattended
update cannot give, and that emulator's update fails. `doctor` reports which case applies where
it runs.

## Exit codes

| Code | Meaning |
| ---- | ------- |
| 0 | no emulator failed (some may be held back, up to date or skipped) |
| 1 | an emulator failed, and the report says what was put back |
