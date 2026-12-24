# 3. A Flatpak's candidate is a Flathub commit, pulled without deploying and checked out whole

Status: accepted

## Context

`check-update --candidate` probes the build an update would install. For a program that is a
release's file. A Flatpak has none: its builds are commits of an OSTree ref on Flathub, and
installing one replaces the deployed build. Four things were measured on Flatpak 1.18.6 and OSTree
2026.6 with a user-installed Dolphin ([research 2](../research/2-flatpak-candidate-scratch-config.md),
[research 45](../research/45-real-probes.md)):

- `flatpak update --no-deploy --commit=<C>` pulls a commit into the installation's repo and leaves
  the deployed build and the active commit alone, but it moves the remote ref to that commit, so
  `flatpak info` then reports it as the latest and is no longer the installed commit.
- Flathub's CDN answers libostree's own pull with a 403, so a pull through `ostree pull` does not
  work. A pull through `flatpak` does.
- `ostree checkout -U` of `/files` alone leaves no `metadata`, and `read_build` reads a folder with
  no `metadata` as an unpacked program and would run it on the host.
- `flatpak run --app-path` runs the checkout in the installed app's sandbox, with the installed
  app's permissions and, unless `--runtime-version` says otherwise, its runtime.

## Decision

- The candidate of an install that is a Flatpak is a Flathub commit of its installed ref: the tip
  of the branch it is installed on (`flatpak remote-info`), or the commit the intent pins. Which
  install is followed is the one `launch` starts, so a machine with a program and a Flatpak of the
  same emulator follows the Flatpak, as `launch` does.
- The commit is fetched with `flatpak update --no-deploy --noninteractive --commit=<C>` in the
  installation the app is in (`--user` or `--system`), never with `ostree pull`, and checked out
  with `ostree checkout -U` in full, into `~/.cache/emukeep/candidates/<emulator>/<commit>/`. The
  checkout is deleted after the probe, whatever its result, Ctrl-C and SIGTERM included. The pulled
  commit stays in the installation's repo, so `update` deploys it without downloading it again.
- The installed commit is the one the deployment's `active` link names, read off the disk. It is
  never `flatpak info`'s, which a pull moves.
- For a Flatpak the channel is the branch of the installed ref, and `pin` is a commit id. A channel
  the intent names that is not the installed branch is refused, not followed, so a script that asks
  for `beta` on a `stable` install does not silently probe `stable`.
- When the candidate's `metadata` names another branch of the runtime than the installed app's, that
  branch is installed for real in the app's own installation, unless `--no-runtime-install` is given,
  and the probe runs with `--runtime-version=<branch>`. A throwaway installation under
  `FLATPAK_USER_DIR` would leave the app's installation untouched, but it downloads the runtime in
  full and throws it away; installing in the app's own installation costs the same download once,
  and leaves the runtime there for `update`, which needs it anyway.
- Everything is fetched from the remote named `flathub`. A Flatpak installed from another remote
  (its deployment's `deploy` file names the origin) has no candidate and is refused before Flathub
  is asked, as is a ref or a pin Flathub does not have: trying again would find the same, so it is
  "nothing to probe" (exit 3) and not inconclusive. A Flathub that cannot be reached is
  inconclusive.
- A tip or a pin that is the installed commit is exit 3, "nothing to probe". Nothing was probed, so
  following ADR 0001 `update` reads it as no update, not as intact. A new commit of the same version
  is probed; a pinned commit of an older version is refused as a downgrade.

## Consequences

- A probe of a system Flatpak asks polkit. `--noninteractive` turns a refusal (over SSH, in a timer)
  into a failure, which is inconclusive, exit 2, and may be tried again.
- A runtime install is the one thing a probe changes outside the cache and the scratch. It is
  reported, with its size, in the report's notes, and `doctor` warns when the newest commit needs a
  runtime that is not installed.
- The probe runs the candidate with the installed app's permissions, so a candidate that asks for
  more (a new `--filesystem`) is not told apart from one that does not.
- Ryubing's Flatpak is refused before anything is fetched, as it was for `--build`.
- Every call to `flatpak` and `ostree` is capped and can be interrupted, so a slow Flathub is an
  inconclusive probe and not a hang.
