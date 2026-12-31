# update and rollback

`emukeep update` puts the build of each emulator's channel in place, but only once
[check-update](check-update.md) has shown that build keeps your intent. Then it re-applies your
settings. It never calls EmuDeck's update or reset functions. `emukeep rollback <emulator>` puts
back the build an emulator had before its last update, with the config it had then.

```
emukeep update                  # every emulator the intent names
emukeep update cemu eden        # these two
emukeep update --install-timer  # a daily systemd user timer, acting once a week
emukeep update --list-other-flatpaks  # the installed Flatpaks another timer may update
emukeep rollback cemu
```

## What it updates

- The AppImage install of Cemu, Azahar, PCSX2, DuckStation and Ryubing, from the release of the
  channel `[update.<emulator>]` names (`stable` unless it says otherwise).
- A Flatpak installed from Flathub, from a commit of the branch it is installed on.

Any other install is listed as *not updated by emukeep*: a tarball, native or portable install, a
Flatpak from another remote, a target with no probe (RPCS3, shadPS4, a generic target such as
PPSSPP or PrimeHack) or a frontend. An update needs a probe first, and these installs have none.
An emulator with no config yet is listed there too, as a probe needs one: run `emukeep apply`
first, which makes its [first run](first-run.md).

ES-DE and Vita3K update themselves, and the report says so when your intent names them as `esde`
and `vita3k`. emukeep downloads and replaces neither.
[Check that their updaters are on](#es-de-and-vita3k): EmuDeck turns Vita3K's off.

A run of every emulator, with none named, also lists each other installed Flatpak app as not
updated by emukeep, in the user and the system installation, whether or not your intent names it.
[Another timer can update most of those](#the-other-flatpaks).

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

## ES-DE and Vita3K

Each checks for a new version when it starts, and asks before it installs one.

| | Where the setting is | In its file | When it is on |
|---|---|---|---|
| ES-DE | *Other settings*, *Check for application updates* | `ApplicationUpdaterFrequency` in `es_settings.xml` | any value but *Never*; the default is *Always* |
| Vita3K | *Emulator* tab of the settings, *Update Check Mode* | `check-for-updates-mode` in `~/.config/Vita3K/config.yml` | *Check* (`1`), its own default |

The config EmuDeck gives Vita3K has `check-for-updates-mode: 0`, which is *Don't Check*: Vita3K
then says nothing of a new version until you ask it with *Help*, *Check for updates*. To turn the
check on and keep it on when EmuDeck writes its config again, name it in your intent:

```toml
# emulators/vita3k.toml
[paths]
"config.yml" = { path = "~/.config/Vita3K/config.yml", format = "yaml" }

["config.yml"]
check-for-updates-mode = 1
```

## The other Flatpaks

emukeep updates no Flatpak it cannot probe. `emukeep update --list-other-flatpaks` prints the
installed apps something else may update, one per line: the installation (`user` or `system`) and
the full ref. It updates nothing, asks the network nothing and writes nothing.

```
user app/com.google.Chrome/x86_64/stable
system app/org.jellyfin.JellyfinDesktop/x86_64/stable
```

The list covers the user and system installations only. An emulator your intent names and emukeep
can test is never in it, even when the last run held its build back, failed or skipped it. That
goes for every copy of its Flatpak: one in the other installation, on another branch, or beside an
AppImage that `launch` starts instead. emukeep updates at most one copy, the one `launch` starts, so
each other copy is left off with the reason on stderr, and a full `emukeep update` says it too:
update that copy by hand, or uninstall it. With Eden's AppImage beside its Flatpak, emukeep updates
neither, as it has no source to download Eden's AppImage from. A copy emukeep cannot test (from a
remote other than Flathub, or Ryubing's Flatpak) is listed.

When the intent or the installed apps cannot be read, it prints no app and exits 1. Without Flatpak installed, it prints nothing and exits 0.

To have these apps updated weekly, write the two files below yourself; `--install-timer` installs
only emukeep's own timer. They expect emukeep in `~/.local/bin`, so change the path if yours is
elsewhere (`command -v emukeep` says where). systemd does not see the variables of your shell, so
if your intent dir is not `~/.config/emukeep`, add `--intent <dir>` after
`--list-other-flatpaks`.

`~/.config/systemd/user/flatpak-update-others.service`:

```ini
[Unit]
Description=Update the Flatpaks emukeep does not update

[Service]
Type=oneshot
TimeoutStartSec=2h
ExecStart=/bin/sh -c 'list=$$("%h/.local/bin/emukeep" update --list-other-flatpaks) || exit 1; \
  failed=0; \
  echo "$$list" | { \
    while read -r installation ref; do \
      [ -n "$$ref" ] || continue; \
      flatpak update "--$$installation" --noninteractive "$$ref" </dev/null || failed=1; \
    done; \
    exit $$failed; }'
```

`~/.config/systemd/user/flatpak-update-others.timer`:

```ini
[Unit]
Description=Weekly update of the Flatpaks emukeep does not update

[Timer]
OnCalendar=weekly
Persistent=true
RandomizedDelaySec=1h

[Install]
WantedBy=timers.target
```

Then enable the timer. To try it at once, start the service, which updates the listed apps now,
and read what it did:

```
systemctl --user daemon-reload
systemctl --user enable --now flatpak-update-others.timer
systemctl --user start flatpak-update-others.service
journalctl --user -u flatpak-update-others.service
```

The service updates only the refs on the list, one at a time. When the list fails or is empty, it
updates nothing. Keep it that way if you change it: `flatpak update` with no ref updates every
app, the emulators emukeep holds back included. When one app fails to update, the others are still
updated and the unit ends as failed, which `systemctl --user --failed` shows.

`flatpak update` of an app also updates the runtime it runs on when a newer one is there. Runtimes
are shared, so this can change the runtime of an emulator emukeep follows, with no probe.

A system app goes through polkit, as with [emukeep's own timer](#the-timer): where polkit would
ask for a password, that app's update fails.

## Exit codes

| Code | Meaning |
| ---- | ------- |
| 0 | no emulator failed (some may be held back, up to date or skipped) |
| 1 | an emulator failed, and the report says what was put back; with `--list-other-flatpaks`, the intent or the installed apps cannot be read |
