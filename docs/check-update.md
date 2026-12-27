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

`--candidate` follows the install that `emukeep launch` starts, the first there is of an
AppImage, a Flatpak and a native install. For Ryubing, the build unpacked in
`~/Applications/publish` comes before those.

### A program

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
reported with its reset time and never retried. Eden, Dolphin and RetroArch have no release to
download for a program install: use `--build`.

### A Flatpak

The candidate is a Flathub commit of the installed ref (Eden, Dolphin and RetroArch, and Cemu,
Azahar, PCSX2 and DuckStation when they are Flatpaks):

- The channel is the branch the app is installed on. Leave `channel` out, or name that branch; any
  other is refused (exit 3), listing the branches Flathub has. `pin` is a Flathub commit id, its 64
  lowercase hexadecimal digits; without one the candidate is the tip of the branch.
- Only Flathub is followed: an app installed from another remote is refused (exit 3) before
  anything is asked, as is a pin Flathub does not have.
- The commit is pulled with `flatpak update --no-deploy --commit=<commit> --noninteractive` in the
  installation the app is in (`--user` or `--system`). The installed build and its active commit are
  not changed. The commit stays in the installation's repo, so a later update does not download it
  again.
- The whole commit is checked out with `ostree checkout` into
  `~/.cache/emukeep/candidates/<emulator>/<commit>/` and run with `flatpak run --app-path`. The
  checkout is deleted when the probe ends, whatever the result, Ctrl-C and SIGTERM included.
- When the tip, or the pinned commit, is the commit already installed, nothing is pulled or run:
  exit 3, `nothing to probe: <commit> is the installed commit`. A pinned commit of an older version
  is a downgrade and is refused; a new commit of the same version is probed.
- When the candidate runs on another branch of the runtime than the installed app, that branch is
  installed for real in the app's own installation, and the report says so with its download size.
  `--no-runtime-install` installs nothing: the probe is then inconclusive (exit 2), naming the
  runtime branch and its size. A branch that is already installed, in any installation, is used as
  it is.
- The probe is inconclusive when Flathub cannot be reached or the pull, the runtime install or the
  checkout fails. A system installation asks polkit; with no prompt to answer (over SSH, in a timer)
  the refusal is such a failure.
- The candidate runs with the installed app's permissions, not its own.
- The report names the installed commit and the candidate commit beside the versions, and `--json`
  carries them as `installed_commit` and `candidate_commit`.

Ryubing's Flatpak is refused before anything is fetched.

## What `doctor` checks

Under `check-update / update`: gamescope with `--backend headless`; for a target installed as a
Flatpak, Flatpak 1.14.10 or newer, `ostree` on `PATH`, and, when the newest commit needs a runtime
that is not installed, the room for it (a warning, giving its download size, when the installation
is short of it); a channel the emulator's releases have (for a Flatpak, the installed branch); the
GitHub API with its rate limit; and disk space for candidates.
