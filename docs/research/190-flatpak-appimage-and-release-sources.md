# Facts about Flatpak, gamescope, release sources and polkit that emukeep relies on

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on
2027-01-01, when comments were removed. A fact here was not checked again against upstream. The
comments did not say whether a fact was observed or read from source unless it says so below. Paths
are relative to a crate's `src`.

## gamescope and Wayland

- gamescope crashes when it is itself given the `WAYLAND_DISPLAY` that emukeep uses to hide the
  session (`WAYLAND_DISPLAY=emukeep-no-wayland`). So `/usr/bin/env` sets it for the program, inside
  the nested display (`emukeep` `first_run/launch.rs`, `of`).
- With `WAYLAND_DISPLAY` only unset, libwayland tries `wayland-0`, which is the session's own socket
  on most desktops. A socket name that does not exist is needed (`NO_WAYLAND`, same file).
- A Flatpak sandbox finds the Wayland socket even with the variable unset. It takes
  `flatpak run --nosocket=wayland --socket=x11` (same function).

## Flatpak

| Subject | Fact | Used by (`emukeep-core`, unless said) |
|---|---|---|
| End of an app | `flatpak ps` still lists an app for most of a second after it has ended. | `emukeep` `first_run/mod.rs`, `gone` |
| Instances | `flatpak ps --columns=instance,pid,child-pid,application`. `child-pid` is bwrap, the sandbox's init. The emulator is a descendant of it. `pid` is in the tree of what `flatpak run` became. | `update/system/launcher.rs`, `Build::find_instance`, `parse_ps` |
| Locale | Sizes are printed in the user's locale (`22,1 MB`). With `LC_ALL=C` they are `22.1 MB`. | `update/system/flatpak/mod.rs`, `SystemFlatpak::run` |
| Size units | `bytes`, `kB`, `MB`, `GB`, `TB`, in powers of 1000. | `update/system/flatpak/read.rs`, `parse_size` |
| Missing commit | Flatpak 1.18 says `Server returned status 404` for a commit Flathub does not have, and `No such ref` for a ref. Older versions say `Can't find ref`. | `update/system/flatpak/read.rs`, `is_missing` |
| Unreachable Flathub | The error names the commit's URL, whose hex digits may hold `404`. So only `status 404` is matched. | same |
| Not installed | `flatpak info` exits 1 and says `not installed`. | `update/system/flatpak/mod.rs` |
| Commit ids | 64 hexadecimal digits. OSTree reads lowercase only. | `update/candidate/flathub.rs`, `is_commit` |
| Deploy file | A deployment's `deploy` file is a GVariant whose first member is the origin remote. | `emukeep-core` `tests/update_flathub.rs`, `installed_from` |
| Durations | Asking Flathub took 1 to 2 s, and checking out 61 MB took 0.2 s (measured). An app's commit is tens of MB and a pull is a delta against the installed commit. A runtime is hundreds of MB. | `update/system/flatpak/mod.rs`, `Waits` |
- `flatpak ps` answers in well under a second; it is given 10 s (`adapters/process.rs`, `LISTING_WAIT`).
- `printenv NAME` exits 1 when the variable is not set, which is how a sandbox is asked for one
  (`update/system/launcher.rs`).

## polkit

`pkcheck --action-id org.freedesktop.Flatpak.app-update --process <pid>` (`update/system/polkit.rs`,
`polkit_context`):

- Exit 0 is authorised, 2 is allowed only after a password, 1 and 3 are refused.
- Without `-u` it never waits for a person. It waits only for polkit on the system bus, and D-Bus
  gives such a call 25 s.

## GitHub and Forgejo releases

- An exhausted GitHub rate limit is a 403 or 429 with `x-ratelimit-remaining: 0`.
  `x-ratelimit-reset` is in seconds since the Unix epoch (`update/candidate/fetch.rs`,
  `rate_limited`).
- Asking `api.github.com` for the rate limit uses none of it (`update/candidate/budget.rs`,
  `budget`).
- GitHub publishes a sha256 for each asset and Forgejo does not (`update/candidate/source.rs`,
  `Source`). An emulator's build is under 150 MB (`update/system/http.rs`, `DOWNLOAD_WAIT`).
- ring's rustls provider is marked deprecated only because it lacks post-quantum key exchange, which
  the release servers do not need (`update/system/http.rs`, `agent`).

## Emulators

- Azahar writes its config before its window maps (`emukeep-core` `update/run/tests.rs`). The lost
  close request that follows from it is in [research 45](45-real-probes.md).
