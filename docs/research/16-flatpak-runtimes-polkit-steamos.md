# Flatpak check-update constraints: runtimes, system installs, SteamOS version (ticket #16)

Follow-up to #2 ([2-flatpak-candidate-scratch-config.md](2-flatpak-candidate-scratch-config.md)).
Read on 2026-12-09. Sources: Flatpak 1.18.6 (`flatpak/flatpak` tag `1.18.6`, `7a986ba`; line
numbers refer to it), the polkit policy and rules installed with Arch's flatpak 1.18.6 on this
machine, Valve's SteamOS package mirror, and Flathub metadata from `flatpak remote-info`.
Nothing was installed or updated.

## Answer

- **(a) A new runtime cannot be used straight from a `--no-deploy` pull.** `flatpak run`
  resolves the runtime (also for `--runtime=`, `--runtime-version=` and `--runtime-commit=`)
  through `flatpak_find_deploy_for_ref`, and that needs a *deployed* runtime. `--usr-path`
  can mount an `ostree checkout` of the new runtime on `/usr`. It still needs some deployed
  runtime as an anchor, and it drops the runtime's extensions (the GL/Vulkan drivers) from
  `LD_LIBRARY_PATH`, so it is fragile for a GPU emulator. Best route: **install the new
  runtime branch for real, in the same installation as the app**, before the update. The
  update needs it anyway, so the download is not wasted. Then run the candidate with
  `--app-path=<checkout> --runtime-version=<new branch>`. A throwaway `FLATPAK_USER_DIR`
  install stays the zero-footprint fallback. It downloads the app, the runtime and the GL
  extension, and it hides the real user installation.
  Sizes from Flathub, full download / installed: KDE 6.10 392 / 1100 MB, KDE 6.11 413 / 1100 MB,
  Freedesktop 25.08 260 / 671 MB, Freedesktop 26.08 283 / 725 MB, GL.default 26.08
  150 / 470 MB. The GL extension is needed only when the Freedesktop base changes.
- **(b) No polkit prompt for an installed system app, in an active local session.** A system
  `--no-deploy` update still calls the system helper's `Deploy`. The helper authorises it as
  `org.freedesktop.Flatpak.app-update`, and the revokefs fd as `modify-repo`. Both are
  `allow_active=yes`. A runtime that is *not yet installed* maps to `runtime-install`
  (`auth_admin_keep`). The shipped rules file grants it with no prompt to active, local
  members of the privileged group (`wheel` on Arch/SteamOS). From SSH or an inactive
  session, every action falls back to `auth_admin` and fails under `--noninteractive`. A
  `--user` or `FLATPAK_USER_DIR` installation never uses the system helper, so it never
  involves polkit.
- **(c) SteamOS stable (3.9.x) ships Flatpak 1.18.4**, from Valve's `holo-3.9` repo as
  `flatpak 1:1.18.4-0.1`. The previous stable, 3.8, has `1:1.16.6+r51`. The 3.10 preview
  pulls `1:1.18.4-2` from `extra-3.10`. All of them are well above 1.14.10, so
  `--app-path` and `--usr-path` are available.
- **(d) Ryubing on Flathub is `io.github.ryubing.Ryujinx`, version 1.3.3**, on
  `org.freedesktop.Platform//25.08`, with command `ryujinx-wrapper`. The last commit is dated
  2026-04-19, "Update to 1.3.3 (#28)". The manifest repo `github.com/flathub/io.github.ryubing.Ryujinx`
  **was taken down by a Nintendo DMCA notice (2026-06-30)**, and cloning it returns 403, so the
  manifest itself could not be read. Its metadata sets no environment and no `--persist`, and
  `filesystems=home:ro;xdg-pictures;…`. The config is therefore at the Flatpak XDG default,
  `~/.var/app/io.github.ryubing.Ryujinx/config/Ryujinx/Config.json`. This is inferred: the
  `ryujinx-wrapper` script was not read and could pass `--root-data-dir`. Flathub is not EOL,
  but the app has no newer build, so check-update for it has nothing to compare right now.

## (a) Runtimes for a candidate commit

| Route | Works with a `--no-deploy` runtime? | Evidence |
|---|---|---|
| `flatpak run --runtime=…`, `--runtime-version=…` | No. They build a runtime ref, then call `flatpak_find_deploy_for_ref`, which calls `flatpak_dir_load_deployed`. | `common/flatpak-run.c:3380-3394`, `common/flatpak-dir-utils.c:265-317` |
| `flatpak run --runtime-commit=C` | No. The same lookup filters by commit, and only deployed commits exist there. Same as `--commit` in #2. | `flatpak-run.c:3392`, `flatpak-dir.c:3828-3850` |
| `flatpak run --usr-path=<ostree checkout of runtime>` | Partly. It mounts PATH on `/usr`, and the deployed runtime moves to `/run/parent/usr`. A deployed runtime is still required (`flatpak-run.c:3392`, then the custom fd at `:3441-3457`). The ld.so cache is off (`:3600-3607`). The man page says runtime extensions "will be redirected into /run/parent/usr, and will not be included in the LD_LIBRARY_PATH", and that the option is "usually only useful if combined with --app-path= and --env=LD_LIBRARY_PATH=…". So Mesa/GL.default, which an emulator needs, is not wired up. | `doc/flatpak-run.xml:926-942` |
| Install the new runtime branch in the app's own installation, then `--app-path` + `--runtime-version` | Yes. Runtime lookup searches the user dir first, then the system dirs (`flatpak-dir-utils.c:303-317`), so a runtime deployed anywhere is found. The extensions (GL) come with the install. | same |
| Throwaway `FLATPAK_USER_DIR=<scratch> flatpak --user install …` | Yes, fully isolated. **But** `FLATPAK_USER_DIR` *replaces* the user installation in that lookup (`flatpak-dir-utils.c:315`), so a user-installed app (Dolphin, RetroArch) must be installed into the scratch dir as well. A system app (Eden) is still found. | `flatpak-dir-utils.c:295-317` |
| Plain `ostree pull` from Flathub into a scratch repo, without flatpak | Not usable. Flathub's CDN answers **403** to libostree's default user agent: the same object URL returned 200 to `curl/8` and `flatpak/1.18.6`, and 403 to `libostree/2025.1` (probed). | probe of `dl.flathub.org/repo/objects/…` |

A `--no-deploy` transaction also pulls the candidate's runtime when it is missing. The flag
is transaction-wide, and only uninstall ops are skipped (`common/flatpak-transaction.c:2311,
2783`). So for the "install the runtime first" route, emukeep should run a plain
`flatpak install <installation flag> flathub <runtime>//<branch>`, not rely on `--no-deploy`.
Find the branch with `flatpak remote-info --commit=C flathub <app>` (the `Runtime:` line).

How often this happens: on Flathub today Eden, Dolphin and RetroArch are all on
`org.kde.Platform//6.11`, and Ryubing is on `org.freedesktop.Platform//25.08`. KDE runtime
branches change roughly twice a year and Freedesktop yearly, so most candidate commits need
no new runtime.

**Sizes** (`flatpak remote-info flathub <ref>`, 2026-12-09). "Download size" is the full
compressed size. ostree reuses objects already in the repo, so a real pull can be smaller.

| Ref | Download | Installed |
|---|---|---|
| org.kde.Platform//6.10 | 392 MB | 1.1 GB |
| org.kde.Platform//6.11 | 413 MB | 1.1 GB |
| org.freedesktop.Platform//25.08 | 260 MB | 671 MB |
| org.freedesktop.Platform//26.08 | 283 MB | 725 MB |
| org.freedesktop.Platform.GL.default//26.08 | 150 MB | 470 MB |
| Apps: Eden 0.2.1 / Dolphin 2609b / RetroArch 1.22.2 / Ryubing 1.3.3 | 12 / 22 / 416 / 35 MB | — |

## (b) Polkit for a system `--no-deploy`

- `flatpak_dir_use_system_helper` returns FALSE for a user dir or for root
  (`flatpak-dir.c:3004-3019`). So a `--user` or `FLATPAK_USER_DIR` installation never
  reaches polkit.
- For a system dir, `flatpak_dir_update` pulls into a child repo **as the user** (on a
  revokefs-fuse mount when possible). It then calls the helper's `Deploy` with
  `FLATPAK_HELPER_DEPLOY_FLAGS_NO_DEPLOY` (`flatpak-dir.c:12100-12205`). The helper still
  imports the objects and only skips deployment.
- The helper's authorisation (`system-helper/flatpak-system-helper.c:1902-1979`) ignores
  `NO_DEPLOY`. It picks `app-install`/`runtime-install` when the ref is not installed (or a
  hint flag is set), and `app-update`/`runtime-update` otherwise. `GetRevokefsFd`,
  `CancelPull` and the other repo methods map to `modify-repo` (`:2114-2126`).
- Policy defaults (`org.freedesktop.Flatpak.policy`, any / inactive / active):

| Action | any | inactive | active |
|---|---|---|---|
| app-update, runtime-update, modify-repo, appstream-update, metadata-update | auth_admin | auth_admin | **yes** |
| app-install, runtime-install | auth_admin | auth_admin | auth_admin_keep |

- The rules file (`org.freedesktop.Flatpak.rules.in`, `@privileged_group@` is `wheel` in the
  Arch build) returns YES for app/runtime install and uninstall and `modify-repo` when
  `subject.active && subject.local && isInGroup(wheel)`. SteamOS's `holo-3.9` flatpak package
  ships both files (`usr/share/polkit-1/actions/org.freedesktop.Flatpak.policy`,
  `usr/share/polkit-1/rules.d/org.freedesktop.Flatpak.rules`, from the repo's `.files` DB).
  The `deck` user is reported to be in `wheel` (Steam Community; not verified on a Deck).
- For emukeep: a candidate pull for Eden (a system app that is already installed) needs no
  prompt when run from the Deck's own session, whether Desktop or Game Mode. A new runtime for
  a system app is also prompt-free *if* the user is in `wheel`. Run with
  `--noninteractive` so a missing authorisation fails fast instead of hanging in Game Mode.
  Over SSH, expect a failure and report it.

## (c) SteamOS Flatpak version

Valve's package mirror `steamdeck-packages.steamos.cloud/archlinux-mirror/`, read from each
repo's `.db`:

| SteamOS | Repo | flatpak |
|---|---|---|
| 3.8 (previous stable) | holo-3.8 | 1:1.16.6+r51+g80b7aa9eb91c-1.1 |
| 3.9 (current stable, 3.9.5 released Oct 2026) | holo-3.9 | **1:1.18.4-0.1** |
| 3.10 (preview, Nov 2026) | extra-3.10, not overridden in holo-3.10 | 1:1.18.4-2 |

`holo` packages override Arch's `extra`, which carries `1:1.18.0-1` in `extra-3.9`.
`ostree` is in `extra-3.9` (2026.2) as a flatpak dependency, so the `ostree checkout` step
from #2 is available. The 3.9.5 stable date and the 3.10 preview come from news coverage
(Phoronix, GamingOnLinux). Valve's release notes do not mention Flatpak.

## (d) Ryubing on Flathub

- `flatpak remote-info --show-metadata flathub io.github.ryubing.Ryujinx`:
  `runtime=org.freedesktop.Platform/x86_64/25.08`, `command=ryujinx-wrapper`,
  `shared=network;ipc;`, `devices=all;`,
  `filesystems=home:ro;xdg-pictures;xdg-run/app/com.discordapp.Discord:create;`. It has no
  `[Environment]` section and no `persistent=`.
- `--log`: tip `096c5ffb…`, "Update to 1.3.3 (#28) (b1562204a4a2)", 2026-04-19. Before it,
  1.3.2 (2025-06-10). The Flathub API reports `is_eol: false`, license MIT, developer
  "Ryubing", and no `flathub::manifest` URL.
- Manifest: GitHub returns 403 for `flathub/io.github.ryubing.Ryujinx`. GitHub's DMCA repo
  lists it, with 5 forks, in `2026/06/2026-06-30-nintendo.md` ("The entire repository is
  infringing"). It was not read through other mirrors.
- Config path: Ryujinx resolves its base dir from .NET `ApplicationData`, which is
  `$XDG_CONFIG_HOME` (see #6). Flatpak sets that to `~/.var/app/<id>/config`, so the config
  is `~/.var/app/io.github.ryubing.Ryujinx/config/Ryujinx/Config.json`. This is
  **inferred**: the wrapper script could not be read. Confirm it on a machine with the app
  installed (`flatpak run --command=cat io.github.ryubing.Ryujinx /app/bin/ryujinx-wrapper`).
  `home:ro` lets the app read, but not write, a host `~/.config/Ryujinx`.

## Limits

- Nothing was run against a real candidate or a new runtime. The runtime and polkit
  behaviour comes from reading the source.
- The `--usr-path` + GL-extension problem was read from the man page and the source, not
  probed with an emulator.
- The SteamOS versions come from the repo databases, not from a Deck. A Deck may run a
  different branch (beta/preview). `flatpak --version` on the device settles it.
- Ryubing's wrapper and manifest are unverified (DMCA takedown).

## Sources

- Flatpak 1.18.6: `common/flatpak-run.c`, `common/flatpak-dir.c`, `common/flatpak-dir-utils.c`,
  `common/flatpak-transaction.c`, `system-helper/flatpak-system-helper.c`,
  `system-helper/org.freedesktop.Flatpak.rules.in`, `doc/flatpak-run.xml` —
  https://github.com/flatpak/flatpak/tree/1.18.6
- Installed policy: `/usr/share/polkit-1/actions/org.freedesktop.Flatpak.policy`,
  `/usr/share/polkit-1/rules.d/org.freedesktop.Flatpak.rules` (Arch flatpak 1.18.6)
- SteamOS package mirror: https://steamdeck-packages.steamos.cloud/archlinux-mirror/ (`holo-3.8`,
  `holo-3.9`, `holo-3.10`, `extra-3.9`, `extra-3.10` `.db`/`.files`)
- SteamOS 3.9.5: https://www.phoronix.com/news/SteamOS-3.9.5,
  https://www.gamingonlinux.com/2026/10/steamos-3-9-5-released-with-plasma-6-7-linux-7-2-security-fixes-better-steam-frame-wireless-adapter-support/
- `deck` in `wheel`: https://steamcommunity.com/app/1675200/discussions/0/3839927720688979254
- Flathub: `flatpak remote-info [--show-metadata|--log] flathub <ref>`;
  https://flathub.org/api/v2/appstream/io.github.ryubing.Ryujinx
- DMCA notice: https://github.com/github/dmca/blob/master/2026/06/2026-06-30-nintendo.md
