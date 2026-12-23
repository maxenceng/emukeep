# check-update

`emukeep check-update <emulator> --build <path>` (or `--candidate`) starts a build of an emulator on
a scratch copy of your config and says what becomes of each entry of your intent. Your own files
are read before and compared after, and are never written.

```
emukeep check-update cemu --candidate
emukeep check-update azahar --build ~/Downloads/azahar.AppImage --json
```

## What it does

1. Reads the build (an AppImage, an unpacked folder, or a Flatpak app folder, run with
   `flatpak run --app-path`; never through an EmuDeck launcher) and its version, and refuses a
   downgrade.
2. Copies every config the intent writes into a scratch (`~/.cache/emukeep/scratch`; for a Flatpak,
   `~/.var/app/<id>/emukeep-scratch`), pointing the absolute paths inside at the copy, stages the
   intent in it with the installed version's tables, and seeds the keys that would stop the build
   on a prompt. A Flatpak build gets its XDG folders from `env` run inside the sandbox, and the
   build is started only once the sandbox shows them pointing at the scratch.
3. Runs the build under `gamescope --backend headless` (or with no display, where the emulator has
   a headless mode), waits for what its recipe says it writes, and closes it the way the recipe
   says. Every wait is capped by `--timeout` (120 s), counted from the build's start, after which
   the build is killed. Ctrl-C or SIGTERM kills the build too, and the probe still removes its
   scratch and compares your files.
4. Reads the saved config back with the candidate's tables and judges each entry: **kept**,
   **renamed** (with where it went), **dropped**, **reset** (another value, or back at its default)
   or **meaning changed** (the same stored value, another meaning). Keys the build added are listed
   for information.

## Exit codes

| Code | Meaning |
| ---- | ------- |
| 0 | every entry kept |
| 1 | an entry was renamed, dropped, reset or changed meaning |
| 2 | the probe could not tell, and the report says why |
| 3 | nothing was probed, and the report says why (see the [ADR](adr/0001-check-update-exit-3.md)) |

`--json` prints the same report as JSON, as `doctor` and `apply` do.

## `--candidate`

The channel comes from the intent:

```toml
[update.cemu]
channel = "stable"   # the default
pin = "v2.5"         # optional: one release, by tag
```

The build is downloaded to `~/.cache/emukeep/candidates/<emulator>/<version>/` and verified by the
sha256 GitHub publishes for the asset (Ryubing's Forgejo publishes none, so only its size is
checked, and the report says so). A download that does not verify is deleted and refused.
`GITHUB_TOKEN` is used when set, releases are cached by ETag, and an exhausted rate limit is
reported with its reset time and never retried. Eden, Dolphin and RetroArch have no source that is
not a Flatpak: use `--build`.

## What `doctor` checks

Under `check-update / update`: gamescope with `--backend headless`, Flatpak 1.14.10 or newer when a
probed target is a Flatpak, a channel the emulator's releases have, the GitHub API with its rate
limit, and disk space for candidates.
