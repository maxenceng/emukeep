# Can a Flatpak emulator's candidate build run against a scratch config? (ticket #2)

Read on 2026-12-09 against Flatpak 1.18.6 (`flatpak/flatpak` tag `1.18.6`, `7a986ba`; line
numbers refer to it), the installed Flathub builds of Eden 0.2.1 (system install), Dolphin
2609b and RetroArch 1.22.2 (user installs), and the `master` sources of Dolphin, RetroArch
and Eden on 2026-12-09. Claims marked *probed* were checked on this machine with
`flatpak run --command=printenv/ls/sh` (the emulator binaries were never started), or with
`ostree checkout` into `/tmp`.

## Answer

**Yes, for all three, without touching the installed build or the user's real config.**
But `flatpak run --commit` and `flatpak run --env=XDG_CONFIG_HOME=…`, the two obvious
routes, both fail. Routes that work:

1. **Fetch without deploying**: `flatpak update [--user|--system] --no-deploy [--commit=C] <app>`
   pulls the candidate into the installation's OSTree repo and leaves the deployed build alone.
2. **Materialise it**: `ostree checkout --repo=<installation>/repo -U --subpath=/files C <dir>`
   writes the candidate's `/app` tree to a scratch dir. *Probed*: works as a normal user for
   both `~/.local/share/flatpak/repo` and the system repo `/var/lib/flatpak/repo` (both
   `mode=bare-user-only`).
3. **Run it in the installed app's sandbox**: `flatpak run --app-path=<dir> <app>` mounts the
   checkout on `/app` instead of the deployed build. *Probed* on Dolphin: `/app/bin` was the
   checkout, the deployed build sat at `/run/parent/app`, and `ldd` resolved every library.
4. **Point it at a scratch config**: set the XDG dirs *inside* the sandbox via
   `--command=env <app> XDG_CONFIG_HOME=… XDG_DATA_HOME=… <real command>`. Alternatively use
   the emulator's own switch: Dolphin `-u`/`DOLPHIN_EMU_USERPATH`, RetroArch `--config`,
   Eden a `user/` portable dir in `--cwd`. Put the scratch dir under `~/.var/app/<id>/`,
   which every app can always write, or expose it with `--filesystem=`.

Fallback if `--app-path` is missing or the candidate needs a runtime that is not installed:
a **throwaway parallel installation** with
`FLATPAK_USER_DIR=<scratch> flatpak --user install/update --commit=C`. It is fully isolated but
downloads the full runtime (KDE 6.x, hundreds of MB). It *still shares `~/.var/app/<id>`*,
so step 4 is needed either way.

For emukeep: check-update can cover the three Flatpaks in v1. The design is: detect the
candidate (`remote-info`), pull it with `--no-deploy`, check it out, run it with
`--app-path` and redirected XDG dirs on a copy of the config, diff, then delete the checkout.
Eden is a **system** install, so its `--no-deploy` pull goes through the system helper and
may ask for polkit auth.

## Fetching a candidate without replacing the installed one

| Mechanism | Works? | Evidence |
|---|---|---|
| `flatpak remote-info --log flathub <app>` | Yes, read-only. Lists commits with subject/date. `--commit=C` shows that commit's runtime. | *Probed*: Dolphin history shows `d9d4e09…` (installed, 2026-11-14) and `3aa5af0…` "kde_611" (runtime bump). `flatpak-update(1)` points to it for `--commit`. |
| `flatpak update --no-deploy [--commit=C]` | Yes. "Download the latest version, but don't deploy it". A later `--no-pull` update deploys from cache. | `flatpak-update(1)`, `flatpak update --help` |
| `flatpak run --commit=C` | **Only for a deployed commit.** `flatpak_find_deploy_for_ref` → `flatpak_dir_load_deployed`, which fails with "(commit %s) not installed" when there is no deploy dir. A `--no-deploy` pull has no deploy dir. | `common/flatpak-dir.c:3828-3850` |
| Keep the old deploy next to the new one | No. `update` deploys the new commit, then undeploys `old_active`. | `common/flatpak-dir.c:10728-10742`. *Probed*: each of the three apps has exactly one commit dir under `…/x86_64/stable/`. |
| `flatpak run --app-path=<checkout>` | Yes. "Instead of mounting the app's content on /app in the sandbox, mount PATH on /app". The ld.so cache is off for a custom `/app` (`flatpak-run.c:3600-3609`), which is harmless. | `flatpak-run(1)`. In Debian's 1.14.10 and 1.16.6 man sources, not in 1.10.8. |
| Second installation, `--installation=NAME` | Needs a root-owned `/etc/flatpak/installations.d` entry. Unsuitable. | `flatpak-installation(5)` |
| Second installation, `FLATPAK_USER_DIR` | Yes, no root. "The location of the per-user installation". | `flatpak(1)` ENVIRONMENT |

`--app-path` caveats:
- Permissions and runtime come from the **installed** app's metadata, not the candidate's.
- When the candidate moves to a new runtime branch (Dolphin's "kde_611" commit shows this
  happens), add `--runtime-version=<branch>`. That runtime must already be deployed;
  otherwise use the `FLATPAK_USER_DIR` route.
- `--app-path` also redirects the app's extensions (locale, debug) to `/run/parent/app`.
  Harmless for a config probe.

## Redirecting the config

- Flatpak sets `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` to
  `~/.var/app/<id>/{data,config,cache,.local/state}` in `flatpak_context_apply_env_appid`
  (`flatpak-context.c:4098-4125`).
- **It does this after** applying `--env` vars: `flatpak_run_apply_env_vars` runs at
  `flatpak-run.c:3628`, and `flatpak_run_add_environment_args` runs at `:3851`. So
  **`--env=XDG_CONFIG_HOME=…` is silently overwritten**. *Probed*: it printed
  `~/.var/app/org.DolphinEmu.dolphin-emu/config`, while `--env=HOME=/tmp/h` and `--env=FOO=bar`
  did take effect.
- Setting it inside the sandbox works. *Probed*:
  `flatpak run --command=env <app> XDG_CONFIG_HOME=/x printenv XDG_CONFIG_HOME` → `/x`.
- The sandbox's `/tmp` is private. *Probed*: a host `/tmp` file was invisible. So the
  scratch dir must be under `~/.var/app/<id>/` (always mounted rw) or exposed with
  `--filesystem=<dir>`. Eden has no home access. Dolphin has only `host:ro`.
- `--persist` only matters for apps without home access, and maps a home subpath onto the
  per-app dir. It does not help here.

| Emulator (install) | Real config | Launch command | Scratch options |
|---|---|---|---|
| Eden `dev.eden_emu.eden` (system) | `~/.var/app/dev.eden_emu.eden/config/eden/qt-config.ini`, data in `…/data/eden/` | `eden-launcher` (Discord-IPC symlinks, then `eden "$@"`) | XDG override via `--command=env`. Or a portable dir: on Linux Eden uses `$CWD/user/` (with `config/`, `cache/` under it) if it exists (`src/common/fs/path_util.cpp:135-142`, `PORTABLE_DIR="user"`), so `flatpak run --cwd=<scratch>` works. No config-path CLI flag. **Caveat**: `qt-config.ini` stores absolute `nand_directory`, `sdmc_directory`, `load_directory`… pointing at the real `data/eden`, so the scratch copy must rewrite them. |
| Dolphin `org.DolphinEmu.dolphin-emu` (user) | `~/.var/app/…/config/dolphin-emu/*.ini` + `…/data/dolphin-emu/` (XDG split) | `dolphin-emu-wrapper` → `dolphin-emu "$@"` | `-u/--user <dir>` "User folder path" (`UICommon/CommandLineParse.cpp`) or env `DOLPHIN_EMU_USERPATH` (`UICommon.cpp:408-431`, not clobbered by Flatpak). Both use the **unified** layout (`<dir>/Config/Dolphin.ini`), unlike the XDG split, so emukeep must map paths. The XDG override keeps the same layout. `Dolphin.ini` holds absolute ISO paths (harmless for reading). `-C System.Section.Key=Value` sets single keys. |
| RetroArch `org.libretro.RetroArch` (user) | `~/.var/app/…/config/retroarch/retroarch.cfg` (cores, autoconfig, remaps, overrides under the same dir) | `retroarch` | `-c/--config=FILE`, `--appendconfig=FILE` (`retroarch.c:8088,8112,8876`). **Caveat**: the user's cfg stores absolute `libretro_directory`, `joypad_autoconfig_dir`, `input_remapping_directory`, `rgui_config_directory` under `~/.var/app/…`, and `savefile_directory`/`system_directory` under the EmuDeck tree. A scratch run that saves on exit would write to the real dirs unless they are rewritten. Cores can stay pointed at the real (read-only use) dir. |

## Limits

- Nothing here was run end to end with an emulator binary, by design. `--app-path` +
  scratch XDG was probed with `sh`/`ldd` only. Whether each emulator rewrites and normalises
  its config on a headless start-and-quit belongs to the check-update design, not this ticket.
- No candidate exists right now: all three installed commits are the Flathub tip. The
  `--no-deploy` pull was therefore not exercised. Its behaviour is taken from the man page.
- `--app-path`'s first release was not pinned. It is in Debian's 1.14.10 and 1.18.6 packaging,
  not in 1.10.8. The SteamOS Flatpak version should be checked once on a Deck.
- For a system install, the `--no-deploy` pull needs the system helper (polkit). On a Steam
  Deck in Game Mode a prompt may be awkward; a `FLATPAK_USER_DIR` scratch install avoids it,
  at the cost of the runtime download.

## Sources

- Flatpak 1.18.6 source: `common/flatpak-run.c`, `common/flatpak-context.c`, `common/flatpak-dir.c` — https://github.com/flatpak/flatpak/tree/1.18.6
- `flatpak-run(1)`, `flatpak-update(1)`, `flatpak(1)` (local 1.18.6 man pages); https://man7.org/linux/man-pages/man1/flatpak-run.1.html
- Debian flatpak sources (`doc/flatpak-run.xml` per version): https://sources.debian.org/src/flatpak/
- Dolphin: https://github.com/dolphin-emu/dolphin/blob/master/Source/Core/UICommon/CommandLineParse.cpp, https://github.com/dolphin-emu/dolphin/blob/master/Source/Core/UICommon/UICommon.cpp
- RetroArch: https://github.com/libretro/RetroArch/blob/master/retroarch.c
- Eden: https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/common/fs/path_util.cpp, `src/common/fs/fs_paths.h`, `src/yuzu/main.cpp`
- Installed metadata: `flatpak info --show-metadata`, the apps' `bin/` launcher scripts, and the files under `~/.var/app/<id>/`.
