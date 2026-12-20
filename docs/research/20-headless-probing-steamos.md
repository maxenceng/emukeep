# 20. Can emulators be probed headlessly on SteamOS?

Ticket: maxenceng/emukeep#20 (follow-up to #3). Map: maxenceng/emukeep#1.

Question: does SIGTERM reach the emulator through `flatpak run`, an AppImage, and EmuDeck's launcher scripts? Is a nested X server (Xvfb, gamescope headless) available on SteamOS without root? Which first-run dialogs must be pre-seeded in a scratch config, and with which keys? Does RetroArch's save-on-exit write `--appendconfig` values into `retroarch.cfg`?

Method: I read source at the commits below (shallow clones, 2026-12-09) and the SteamOS package mirror. I ran no emulator and no SteamOS image. Each claim cites `file:line` at that commit. **(inferred)** marks behaviour I read from code but did not observe.

| Source | Repo | Commit |
|---|---|---|
| flatpak | github.com/flatpak/flatpak | `7f83d9e` (2026-12-03) |
| bubblewrap | github.com/containers/bubblewrap | `10041dc` (2026-11-25) |
| AppImage type2 runtime | github.com/AppImage/type2-runtime | `fedfad5` (2026-10-19) |
| DuckStation's runtime fork | github.com/stenzek/type2-runtime | `b21dabc` (2024-08-09) |
| linuxdeploy | github.com/linuxdeploy/linuxdeploy | `07333c6` (2026-08-01) |
| gamescope | github.com/ValveSoftware/gamescope | `37c1d3f` (2026-12-08) |
| xdotool | github.com/jordansissel/xdotool | `14ca26a` (2026-09-20) |
| EmuDeck | github.com/dragoonDorise/EmuDeck | `ef32537` (2026-12-09) |
| Flathub manifests | github.com/flathub/{org.DolphinEmu.dolphin-emu, info.cemu.Cemu, org.azahar_emu.Azahar, dev.eden_emu.eden, org.libretro.RetroArch, org.duckstation.DuckStation} | heads on 2026-12-09 |
| Emulators | same commits as #3: PCSX2 `8173f53`, DuckStation `16436db`, Dolphin `5ebf34e`, Cemu `fa7a265`, Eden `0ffa960`, RetroArch `bf38143`, Azahar `8e98b4e`, Ryubing `c2c26de` | |

## Short answers

1. **`flatpak run`: SIGTERM does not reach the emulator.** `flatpak run` execs `bwrap`, and bwrap neither handles nor forwards SIGTERM. Signalling the `flatpak run` PID kills only the outer bwrap; the app keeps running. With `--die-with-parent`, the app gets **SIGKILL**, which skips the exit save. emukeep must find the emulator's own host PID and signal that.
2. **AppImage: SIGTERM does reach the emulator,** as long as AppRun execs it. The type2 runtime execs `AppRun` in the original process, and the FUSE server runs in a child process. linuxdeploy's AppRun is either a symlink or a script that ends in `exec`. Ryubing's `Ryujinx.sh` also uses `exec`. Exception: `--appimage-extract-and-run` forks and waits without forwarding signals.
3. **EmuDeck launchers: SIGTERM does not reach the emulator.** Every v1 launcher runs the emulator as a child process (no `exec`), then runs cloud-sync commands. They also `git reset --hard && git pull` the EmuDeck backend, apply "launch fixes", start cloud sync, and may show zenity dialogs. **emukeep must never probe through them.**
4. **Display: no Xvfb, but gamescope's headless backend works without root (inferred).** `xorg-server-xvfb` is in Valve's package mirror. It is missing from a SteamOS 3.9.5 `pacman -Q` list, and installing it needs root plus a read-only-rootfs unlock that the next update wipes. `gamescope` is in the base image (3.16.x on 3.7–3.9, 3.17 on 3.10) and has had `--backend headless` since 3.14.0. It starts its own Xwayland, sets `DISPLAY` for the child and unsets `WAYLAND_DISPLAY`. `xdotool` is in the 3.9.5 list; `wmctrl` is not.
5. **Closing Cemu and Azahar under gamescope needs a `WM_DELETE_WINDOW` sent by emukeep itself.** `xdotool windowquit` sends `_NET_CLOSE_WINDOW` to the root window, and gamescope does not handle that. `xdotool windowclose` is `XDestroyWindow`, which is not a clean close.
6. **RetroArch: yes, appended values are saved.** RetroArch's own `--help` text says appended settings "are written to the main config whenever it is saved, on exit included". Putting `config_save_on_exit = "false"` in the appended file prevents the save.

## 1. Signals through `flatpak run`

Process tree for a normal (foreground) `flatpak run APP`:

```
flatpak run (PID P)  --execvpe-->  bwrap monitor (still PID P, host)
                                     └─ bwrap pid-1 "init" (new PID namespace)     <- `flatpak ps` CHILD-PID
                                          └─ app command (wrapper script or emulator binary)
                                               └─ emulator (if the command is a wrapper)
```

- `flatpak run` replaces itself with bwrap: `execvpe (flatpak_get_bwrap (), …)` (`common/flatpak-run.c:4026`). It only forks and waits with `--background`, or when `FLATPAK_TEST_COVERAGE` is set (`:3950-4011`).
- Flatpak adds `--unshare-pid` unless `--parent-share-pids` is given (`flatpak-run.c:2437-2438`). bwrap then forks a pid-1 init that runs `do_init` and waits on children (`bubblewrap.c:3500-3534`, `:588-640`). Neither bwrap process installs a SIGTERM handler. bwrap only uses a signalfd for SIGCHLD (`bubblewrap.c:483-561`), and nothing forwards signals.
  - SIGTERM to PID P (the monitor) therefore kills the monitor with the default action. The sandbox lives on.
  - A PID namespace's init only receives signals from an ancestor namespace if it has a handler for them (pid_namespaces(7)). SIGTERM sent to the CHILD-PID (bwrap init) is therefore dropped **(inferred from the kernel rule; bwrap sets no handler)**.
- `--die-with-parent` (`flatpak run -p`, `app/flatpak-builtins-run.c:177,449` → `flatpak-run.c:2462-2465`) makes bwrap call `prctl(PR_SET_PDEATHSIG, SIGKILL)` in the monitor, the init and the app (`bubblewrap.c:370-378,614,3179,3556`). It turns "orphaned" into "**SIGKILLed**", and SIGKILL skips every exit-time write.
- `flatpak kill` sends SIGKILL (`app/flatpak-builtins-kill.c:77`), so it cannot be used for a graceful close.
- `flatpak ps --columns=instance,pid,child-pid,application` reports the bwrap init as CHILD-PID (`app/flatpak-builtins-ps.c:50-51`, read from bwrap's `--info-fd` "child-pid" in `common/flatpak-instance.c:362-396`). The emulator is a **descendant** of that PID: walk `/proc/<child-pid>/task/*/children`. Sending SIGTERM to that host PID is an ordinary same-UID kill, so it works **(inferred)**.

Each Flathub app's `command` decides whether there is one more process level between the init and the emulator:

| Flatpak | `command` | Wrapper execs the emulator? |
|---|---|---|
| `org.libretro.RetroArch` | `retroarch` (binary) | n/a: the emulator is the init's direct child |
| `org.duckstation.DuckStation` | `duckstation-qt` (binary) | n/a |
| `org.DolphinEmu.dolphin-emu` | `dolphin-emu-wrapper` | **No**: a script that ends `dolphin-emu "$@"` (manifest lines 75-87) |
| `info.cemu.Cemu` | `Cemu-wrapper` | **No**: ends `Cemu_relwithdebinfo "$@"` (manifest lines 189-198) |
| `org.azahar_emu.Azahar` | `azahar-launcher` | **No**: bash runs `prlimit --nofile=8192 azahar "$@"` and shows a zenity crash dialog on failure (`azahar-launcher.sh`) |
| `dev.eden_emu.eden` | `eden-launcher` | **No**: `#!/bin/bash -e … eden "$@";` (seraphicfae/dev.eden_emu.eden@c8253d0 `eden-launcher.sh`) |
| `net.pcsx2.PCSX2` | `pcsx2-qt` per the Flathub repo, last touched 2024-04-19 | n/a |
| Ryubing | Flathub repo not reachable (HTTP 403) | **not checked** |

Signal handling in a wrapper is uneven: SIGTERM to the wrapper shell leaves the emulator running. So emukeep should **match the emulator binary by `/proc/<pid>/exe` or `comm` among the descendants of CHILD-PID**, and SIGTERM that process.

## 2. Signals through an AppImage

- The type2 runtime mounts the squashfs. It forks a child that runs `fusefs_main`; the FUSE server then daemonises. The **original process** waits for the mount, then `execv(<mount>/AppRun, argv)` (`src/runtime/runtime.c:1731-1852`). The PID that emukeep spawned therefore *is* AppRun. DuckStation ships with stenzek's fork of the runtime, which has the same `execv` (`src/runtime/runtime.c:1756`).
- When AppRun exits and the keepalive pipe breaks, the FUSE server gets SIGTERM (`runtime.c:590-605`), which unmounts the image.
- `--appimage-extract-and-run` (or `APPIMAGE_EXTRACT_AND_RUN=1`) instead forks, execs AppRun in the child and `waitpid`s in the parent, with no signal forwarding (`runtime.c:1580-1665`). **Do not use it for probes.**
- What AppRun is, for each AppImage:
  - linuxdeploy (used by PCSX2 `appimage-qt.sh:114`, DuckStation `make-appimage.sh:130`, Cemu `dist/linux/appimage.sh:41`, Azahar `CMakeModules/BundleTarget.cmake:108-126`) makes AppRun a symlink to the binary. When plugins add `apprun-hooks` (the Qt and GTK plugins do), AppRun becomes a generated bash script whose last line is `exec "$this_dir"/AppRun.wrapped "$@"` (`src/core/appdir_root_setup.cpp:304-321`).
  - Ryubing: `AppRun → usr/lib/Ryujinx.sh` (`distribution/linux/appimage/build-appimage.sh:29`), which ends `exec $COMMAND "$SCRIPT_DIR/Ryujinx" "$@"` (`distribution/linux/Ryujinx.sh`). With gamemode installed, `gamemoderun` sits in between; it is itself an `exec` wrapper **(inferred)**.
  - Eden: its AppImage is built in a separate CI repo that I did not read. **Not checked.**
- The runtime also honours a `<AppImage>.home` or `<AppImage>.config` directory next to the file: if one is writable, it sets `HOME` or `XDG_CONFIG_HOME` (`runtime.c:1445-1463`). emukeep should check for these, because they move the real config.

## 3. EmuDeck launchers (`tools/launchers/*.sh`)

- Every v1 launcher runs the emulator as a **child process, never through `exec`**, and then runs `cloud_sync_uploadForced; rm -rf "$savesPath/.gaming"`:
  - `pcsx2-qt.sh`, `duckstation.sh`, `azahar.sh`, `ryujinx.sh`: `"${exe[@]}" "${launch_args[@]}"`.
  - `dolphin-emu.sh`: `flatpak run org.DolphinEmu.dolphin-emu "${@}"`.
  - `retroarch.sh`: `flatpak run org.libretro.RetroArch $netplayCMD "${@}"`.
  - `eden.sh`: `"$@"`.
  - `cemu.sh`: `"${EMUPATH[@]}" "${@}"` inside `main`, with stdout piped through `tee`, and a Proton fallback.
- SIGTERM sent to the launcher's bash process ends bash; the child is not signalled, so the emulator keeps running. This is standard non-interactive bash behaviour with no `trap`; none of these scripts sets one.
- The launchers also have side effects before the emulator starts:
  - `git pull` of the backend (each script's line 3).
  - `launcherInit` → `update_launchers` (`functions/launcherInit.sh`).
  - `emulatorInit`, which runs `emulatorCheckAndInstall` (may install the emulator), then `git reset --hard && git pull`, then `emulatorLaunchFixes` (per-emulator `*_launch_fixes`, which can edit config), then cloud-sync download and service start, plus zenity dialogs for AutoMap and CloudSync errors (`functions/helperFunctions.sh:1153-1230,1266-1291`).

  A probe through a launcher would mutate the user's setup, so **emukeep must call the emulator binary, AppImage or `flatpak run` directly.**

## 4. A display without root on SteamOS

| Tool | Available on SteamOS? | Evidence |
|---|---|---|
| `gamescope` | **Yes, in the base image** (it is the Game Mode compositor). SteamOS 3.7: 3.16.14.5; 3.8: 3.16.23.6; 3.9: 3.16.30.2; 3.10/main: 3.17.0 | `steamdeck-packages.steamos.cloud/archlinux-mirror/jupiter-3.{7,8,9,10}/os/x86_64/` |
| `gamescope --backend headless` | **Yes** since gamescope 3.14.0 (`"headless"` is in `src/main.cpp` at tag 3.14.0). Help text: "use headless backend (no window, no DRM output)" (`src/main.cpp:197,437`). It still inits Vulkan on the GPU (`src/Backends/HeadlessBackend.cpp:108-139`), which the Deck has | gamescope source |
| `Xvfb` (`xorg-server-xvfb`) | **Not in the image** as far as I can tell. The package exists in `extra-3.9`/`extra-3.10` (21.1.24/21.1.25), but a SteamOS 3.9.5 `pacman -Q` dump (1209 packages) has `xorg-server`, `xorg-xwayland`, `gamescope`, `xdotool` and no `xorg-server-xvfb`. Installing it needs `sudo steamos-readonly disable` and `pacman`, and an OS update wipes it | mirror listing; gist.github.com/hcartiaux/f5a901d048814dee7adec4830c9e8f5e ("SteamOS 3.9.5 list of packages", one user's dump) |
| `xdotool` | In the 3.9.5 list (4.20260303.1) | same gist |
| `wmctrl` | Not in the 3.9.5 list | same gist |

Details that matter for a probe under `gamescope --backend headless -- <emulator>`:
- gamescope **unsets `WAYLAND_DISPLAY`** and sets `DISPLAY` to its nested Xwayland for the child (`src/main.cpp:1036,1077`). It exports `WAYLAND_DISPLAY` only with `--expose-wayland` (`:1097-1099`). A probe started from Desktop Mode therefore will not leak onto the KDE session. Flatpak apps that have `--socket=wayland` + `fallback-x11` (Eden, Cemu) fall back to X11 **(inferred)**.
- On SIGTERM, gamescope shuts down and then sends SIGTERM to its whole child process tree (`src/main.cpp:500-511,1118-1127`, `src/Utils/Process.cpp:142-155`). By then Xwayland may already be gone, and a Qt or wx app that loses its X connection exits without saving **(inferred)**. So signal the emulator, not gamescope. Children get `PR_SET_PDEATHSIG(SIGTERM)` from gamescope (`Process.cpp:61-66`), which on Flatpak reaches only the bwrap monitor (section 1).
- Window-close for Cemu and Azahar (which have no clean signal path, per #3):
  - `xdotool windowquit` sends `_NET_CLOSE_WINDOW` to the root window (`xdo.c:2013-2033`). gamescope's WM has no `_NET_CLOSE_WINDOW` handler (grep of `src/`).
  - `xdotool windowclose` is `XDestroyWindow` (`xdo.c:2009`), and `windowkill` is `XKillClient` (`xdo.c:2003`). Neither is a clean close.
  - gamescope sends `WM_PROTOCOLS/WM_DELETE_WINDOW` itself only when it closes a virtual connector (`src/steamcompmgr.cpp:10766-10778`).

  **emukeep has to send the `WM_DELETE_WINDOW` ClientMessage itself.** That is about 15 lines of Xlib or xcb (find the window by `_NET_WM_PID`, or by the PID's X client, then `XSendEvent`). Alternatively, ship a tiny helper. **(inferred, verify on device)**
- Nothing here was run on a Deck. Whether Qt or wx emulators start under headless gamescope, with no Vulkan surface to present to, is unverified. Vulkan renderers are not initialised until a game boots, so a no-game start should be fine **(inferred)**.

## 5. First-run dialogs and the keys to pre-seed

All of these modals block a scripted start. Seed them in the scratch config before launching.

| Emulator | Blocking dialog | Trigger | Pre-seed |
|---|---|---|---|
| PCSX2 | "Settings failed to load, or are the incorrect version… reset all settings?" | `PCSX2.ini` exists but fails to load or `[UI] SettingsVersion` ≠ 1 (`pcsx2-qt/QtHost.cpp:1374-1384`, `pcsx2/VMManager.cpp:153,552-557`) | Copy the user's `PCSX2.ini` (or write `[UI] SettingsVersion = 1`) |
| PCSX2 | Setup wizard | Missing or reset config sets `[UI] SetupWizardIncomplete = true` (`QtHost.cpp:1388,1431-1432`) | `[UI] SetupWizardIncomplete = false` (the wizard clears it the same way: `QtHost.cpp:2456`) |
| PCSX2 | Update-available dialog | `[AutoUpdater] CheckAtStartup` defaults to true (`pcsx2-qt/MainWindow.cpp:2289`) | `[AutoUpdater] CheckAtStartup = false` |
| DuckStation | Setup wizard | `[Main]` has neither `SetupWizardIncomplete` nor `SettingsVersion`, or `SetupWizardIncomplete = true` (`duckstation-qt/qthost.cpp:940-951`; the section is `Settings::INTERFACE_SECTION_NAME = "Main"`, `core/settings.cpp:160`) | `[Main] SetupWizardIncomplete = false` |
| DuckStation | Update-available dialog | `[AutoUpdater] CheckAtStartup` default true (`mainwindow.cpp:3211`, `autoupdaterdialog.cpp:115`) | `[AutoUpdater] CheckAtStartup = false` |
| DuckStation | Launcher shortcut question, asked by `QtHost::CheckDesktopFile`. Observed on 2026-12-11 on the 0.1-13119 AppImage under headless gamescope: with only the two seeds above, `settings.ini` was unchanged and no main window geometry was saved on exit; with this key added the geometry was saved. The exit code of the SIGTERM was not captured | Running from an AppImage, `[Main] NoDesktopFile` is not true and `org.duckstation.DuckStation.desktop` is not in the data home (`duckstation-qt/qthost.cpp:601`, read at build 13173) | `[Main] NoDesktopFile = true` |
| Dolphin (Qt) | Analytics permission prompt | `Dolphin.ini [Analytics] PermissionAsked` false. It is shown once the app becomes active (`DolphinQt/Main.cpp:281-297`, `Core/Config/MainSettings.cpp:461-463`) | `Dolphin.ini`: `[Analytics]` `PermissionAsked = True`, `Enabled = False` |
| Dolphin (Qt) | "Unknown Qt platform" | `QT_QPA_PLATFORM` other than xcb/wayland (#3) | Leave it unset or `xcb` |
| Eden | Migration prompt (import from yuzu, Citron, Sudachi or Suyu) | `$XDG_CONFIG_HOME/eden` (or `./user/config` in portable mode) does not exist **and** a legacy emulator dir exists (`src/yuzu/user_data_migration.cpp:29-36,73-80`, `src/common/fs/path_util.cpp:134-145`) | Create the Eden config dir before launch, e.g. by copying `qt-config.ini` in |
| Eden | **"Decryption keys are missing. Install them now?"** (on every start) | `KeyManager::BaseDeriveNecessary()`, i.e. no `prod.keys` (`src/yuzu/main_window.cpp:874,10413-10423`, `src/core/crypto/key_manager.cpp:692-704`) | Link or copy the user's `$XDG_DATA_HOME/eden/keys/` into the scratch data dir (`path_util.cpp:158`) |
| Eden | Update-available dialog | `[UI] check_for_updates` default true (`main_window.cpp:860-866`, `qt_common/config/uisettings.h:141`) | `[UI] check_for_updates=false` |
| Cemu | Getting Started dialog | `settings.xml` missing (`src/gui/wxgui/CemuApp.cpp:280,316-324`) | Copy the user's `settings.xml`. Its `mlc_path` must be writable, or Cemu shows an mlc error dialog (`CemuApp.cpp:330`, `InitializeExistingMLCOrFail`) |
| Cemu | Update check | `check_update` default true (`wxCemuConfig.h:97`, `MainWindow.cpp:875,1309`) | `<check_update>false</check_update>` in `settings.xml` |
| Azahar | Update check | `check_for_update_on_start` default true (`citra_qt.cpp:529`, `uisettings.h:98`) | `[Miscellaneous] check_for_update_on_start=false` (the section 2127.1.1 writes it in, seen in its `qt-config.ini` on 2026-12-19) |
| Azahar | Migration prompt (import from Citra or Lime3DS) | Azahar's data folder does not exist **and** a Citra folder does (observed 2026-12-19, below) | Create the scratch data folder before launch |

Notes:
- Copying the user's real config into the scratch dir clears most of these at once, since the user has already dismissed them. The table lists the keys emukeep should **force** in the copy anyway, because the user may never have dismissed some of them (e.g. an update prompt).
- Scratch-dir switches seen in passing: Dolphin `-u/--user <dir>` (`UICommon/CommandLineParse.cpp:85`); Eden and Cemu use a portable `user/` or `portable/` dir next to the executable, or the XDG variables; and the AppImage `.home`/`.config` dirs (section 2). How to redirect config inside Flatpak is #2's topic.

## 6. RetroArch `--appendconfig` and save-on-exit

- `--appendconfig` files are merged into the same in-memory `config_file_t` as `retroarch.cfg` (`configuration.c:8466-8500`), so their values land in `settings_t`.
- On quit, `config_save_on_exit` triggers `CMD_EVENT_MENU_SAVE_CURRENT_CONFIG` (`retroarch.c:11410-11445` for static builds, `:11540-11543` for dynamic builds). `config_save_file` re-reads the target file and writes **every** setting from `settings_t` into it (`configuration.c:10730-10780`). Appended values are therefore persisted.
- RetroArch's own `--help` states this: "Their settings are written to the main config whenever it is saved, on exit included. To keep them out of it, put config_save_on_exit = \"false\" in the appended file." (`retroarch.c:8111-8122`)
- Two guards:
  - `config_save_file` refuses to save while `RUNLOOP_FLAG_OVERRIDES_ACTIVE` is set (`configuration.c:10766-10771`).
  - `video_driver_restore_cached` only undoes a driver switch that a core forced (`gfx/video_driver.c:7720-7732`). An appended `video_driver = "null"` **is** written back.
- For emukeep:
  - **`apply` and normal use:** never leave an appended file in place.
  - **`check-update` probe:** run against a *scratch copy* with `--appendconfig null.cfg --max-frames=N`, and let it save, because the exit save is the whole point for RetroArch (#3). Then ignore the appended keys (`video_driver`, `audio_driver`, `input_driver`, `config_save_on_exit`, …) when diffing. Alternatively, put `config_save_on_exit = "false"` in the append file if the probe needs no exit write.

## What this means for emukeep

1. **Process targeting:** after spawning, resolve the **emulator's own PID** and signal that.
   - AppImage: the spawned PID is the emulator (AppRun execs). Do not use `--appimage-extract-and-run`.
   - Flatpak: run with `flatpak run` (no `-p`). Read CHILD-PID from `flatpak ps --columns=instance,child-pid,application`, or from `--instance-id-fd`. Then take the descendant whose `exe`/`comm` matches the emulator.
   - Never go through EmuDeck launchers, and never use `flatpak kill`.
2. **Display:** probes that need a window run under `gamescope --backend headless -- <cmd>`. Nothing to install and no root needed (verify on device). Xvfb is not an option on stock SteamOS. The no-display probes from #3 (Ryubing `--no-gui`, `dolphin-emu-nogui -p headless`, RetroArch null driver) are still preferred.
3. **Closing Cemu and Azahar:** emukeep sends `WM_DELETE_WINDOW` itself over the nested `DISPLAY`. xdotool and wmctrl cannot do it under gamescope.
4. **Scratch seeding:** copy the user's config, then force the keys in section 5. For Eden, also link `keys/`.
5. **RetroArch:** appended values leak into whatever `retroarch.cfg` is active, so do this only on scratch copies and mask the appended keys in the diff.

## Eden probe recipe

The Eden adapter's `probe_recipe` is this document applied: a nested display, closed with SIGTERM, the config folder created before Eden starts (so the migration prompt does not show), `[UI] check_for_updates = false` seeded, and the user's `keys/` folder linked into the scratch data folder (so the missing-keys prompt does not show; the link is a step of the recipe, since a copy would duplicate the user's keys).

Observed runs, 2026-12-18, on a CachyOS desktop with gamescope's `--backend headless` (not SteamOS). Each run followed the recipe by hand: no probe runner exists yet.

- **AppImage** (official `Eden-Linux-v0.2.1-amd64-gcc-standard.AppImage` in `~/Applications`; `XDG_CONFIG_HOME` and `XDG_DATA_HOME` pointed at a scratch folder; config folder made first, `[UI] check_for_updates = false` seeded, `keys/` linked). The only window was the main one (`Eden | v0.2.1 | GNU 16.1.1`): no migration prompt, though `~/.config/yuzu` exists, and no missing-keys prompt. SIGTERM to the process closed it within a second with exit code 0, and Eden rewrote the scratch `qt-config.ini` on the way out, keeping `check_for_updates=false`. The process's executable was `/tmp/.mount_<random>/bin/eden`, and `emukeep doctor` reported Eden running while it ran.
- **The AppImage is a sharun bundle.** It has no `usr/`, no metainfo and no release list. `bin/eden` is a launcher; the build is `shared/bin/eden`, whose text holds `Eden v0.2.1 ` right after a table of addresses, with no NUL before it. The adapter reads the version from there.
- **Flatpak: `flatpak run --env=XDG_CONFIG_HOME=… --env=XDG_DATA_HOME=… --filesystem=<scratch>` does not redirect Eden.** It ran on the user's real `~/.var/app/dev.eden_emu.eden` config and data. The scratch data folder stayed empty but for the `keys` link, and the main window showed (`Eden | 58c1e20ee5-HEAD | Clang 22.1.8`). SIGTERM sent to the process `flatpak run` started (`bwrap`) ended it at once with exit code 143. Eden still saved on the way out:
  - into the real `qt-config.ini`, flipping `\default=false` to `\default=true` on three `player_0_*` keys whose values equal the defaults;
  - and into the real `window_state.ini`.

  The real config was restored from a copy taken just before the run. So a Flatpak probe must first be shown to be isolated, without starting Eden (for example with `flatpak run --command=env`). And SIGTERM must reach `/app/bin/eden` inside the sandbox, not `bwrap`. Both remain open.
- **Native:** not run yet (the AUR `eden` build had not been installed).

Keys for a host install: this machine keeps them only in the Flatpak's data folder, so the recipe's link from `~/.local/share/eden/keys` would point at nothing, and a host install would show the missing-keys prompt. The AppImage run linked the Flatpak's `keys/` to observe the recipe working.

## Cemu probe recipe

The Cemu adapter's `probe_recipe` is this document applied: a nested display, closed with `WM_DELETE_WINDOW`, with `check_update = false` and an empty `mlc_path` seeded in the scratch `settings.xml`, so Cemu uses the MLC of its scratch data folder and never opens the user's saves.

Observed run, 2026-12-18, on a CachyOS desktop with gamescope's `--backend headless` (not SteamOS), by hand: no probe runner exists yet. The official 2.6 AppImage was in `~/Applications`.

- **Isolation, proven first.** The real config was copied aside. The build unpacked from the AppImage then ran under `bwrap` with the real home mounted read-only, and `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` pointed at scratch folders. Every file it wrote was in the scratch folders. The AppImage's start-up hooks set no `XDG_*_HOME`. gamescope has to run outside `bwrap`: inside, it refuses `/tmp/.X11-unix`, which then has another owner.
- **AppImage**, with the same variables and no `bwrap`, on a scratch copy of the user's config that `emukeep apply` had seeded. The only Cemu window with a title of its own was the main one (`Cemu 2.6`): no Getting Started dialog, no update prompt and no MLC error. GTK also has helper windows titled `AppRun.wrapped`, so a close must pick the main window by its title.
- **`WM_DELETE_WINDOW`**, sent to that window with `XSendEvent`, closed Cemu in 0.3 seconds with exit code 0. It rewrote the scratch `settings.xml` on the way out, keeping both seeds (`mlc_path` as `<mlc_path />`).
- **The graphic pack entries come back in another order**, with the same packs and presets. A diff of `settings.xml` before and after a probe must compare the pack list without its order.
- **The process** has the executable `/tmp/.mount_Cemu.A<random>/usr/bin/Cemu` and the command name `cemu`, in lower case. `emukeep doctor` reported Cemu running while it ran.
- **Afterwards** the real config, data folder and MLC were unchanged, by checksum or by size and modification time.
- **Flatpak and native:** not run.

## Azahar probe recipe

The Azahar adapter's `probe_recipe` is this document applied: a nested display, closed with `WM_DELETE_WINDOW`, the scratch data folder created before Azahar starts (so the migration prompt does not show), and two seeds in the scratch `qt-config.ini`: `[Miscellaneous] check_for_update_on_start = false`, and `[Data%20Storage] use_custom_storage = false`. The second one matters because a copied config can name the user's real NAND and SD card folders, which a probe would then open.

Observed runs, 2026-12-19, on a CachyOS desktop with gamescope's `--backend headless` (not SteamOS), by hand: no probe runner exists yet. The official 2127.1.1 AppImage was in `~/Applications`. Every run used a scratch copy of the user's config, scratch `HOME` and `XDG_*_HOME` folders, `QT_QPA_PLATFORM=xcb`, no session D-Bus, and a stand-in Citra folder to invite the migration prompt.

- **Isolation, proven first.** The real config was copied aside. The build unpacked from the AppImage ran under `bwrap` with an empty writable folder mounted at the real home's path, so that a write there would be caught; a test write was. Azahar wrote nothing to it: everything went to the scratch folders.
- **AppImage**, with the same variables and no `bwrap`. The only visible window was the main one (`Azahar 2127.1.1`): no migration prompt and no update prompt. Hidden helper windows are titled `Azahar` too, so a close must pick the visible one.
- **`WM_DELETE_WINDOW`**, sent to that window with `XSendEvent`, closed Azahar in 0.3 seconds with exit code 0. It rewrote the scratch `qt-config.ini` on the way out, keeping both seeded values, and pointed `nand_directory` and `sdmc_directory` at the scratch data folder.
- **Without the scratch data folder**, under `bwrap`, the only visible window was the `Migration` prompt, and the close request found no main window.
- **The process** has the executable `/tmp/.mount_azahar<random>/usr/bin/azahar` and the command name `AppRun.wrapped`, so it must be recognised by its executable. A second process, the AppImage's own runtime, runs beside it. `emukeep doctor` reported Azahar running while a renamed copy of the AppImage ran, and not running once it had closed.
- **Afterwards** the real config was unchanged by checksum, and the real data, NAND and SD card folders by size and modification time.
- **Flatpak and native:** not run.

## RetroArch probe recipe

The RetroArch adapter's `probe_recipe` is this document applied: no display, closed with SIGTERM, and six seeds in the scratch `retroarch.cfg`: `video_driver = "null"`, `audio_driver = "null"`, `config_save_on_exit = "true"`, `desktop_menu_enable = "false"`, `history_list_enable = "false"` and `log_to_file = "false"`.

Observed runs, 2026-12-20, on a CachyOS desktop (not SteamOS), by hand: no probe runner exists yet. The 1.22.2 Flatpak (`org.libretro.RetroArch`) ran on a scratch copy of the user's config, which has `config_save_on_exit = "false"`.

- **Isolation, proven first.** The real config was copied aside. `flatpak run` was started with `HOME` set to a scratch folder, `FLATPAK_USER_DIR` set to the real installation, `--nofilesystem=host` and `--filesystem=<scratch>`. With `--command=sh` in place of RetroArch, `XDG_CONFIG_HOME` was in the scratch folder, a file touched there landed in it, and the real `~/.var/app` did not exist inside the sandbox.
- **No display.** The Wayland, X11 and PulseAudio sockets were all withheld, and the network too.
- **With only the first three seeds RetroArch aborted** (SIGABRT) at start and saved nothing: the Flatpak's build has the Qt desktop menu, and Qt finds no display. `desktop_menu_enable = "false"` cures it; `ui_companion_enable = "false"`, which the config already had, does not.
- **SIGTERM**, sent to the `retroarch` process and not to `flatpak run`, ended it in under 0.1 seconds with exit code 0. It rewrote the scratch `retroarch.cfg`, adding about 120 keys the old file lacked and keeping the seeds looked at (both drivers and `config_save_on_exit`).
- **With `config_save_on_exit = "false"`** it ended the same way and left the file as it was, so the seed is needed.
- **Absolute paths in a copied config lead back to the user's folders.** With those paths pointed at a decoy folder, RetroArch wrote four history lists (`playlists/builtin/content_*history.lpl`) there at every run. With `history_list_enable = "false"` it wrote nothing there. `log_to_file = "false"` is seeded for the same reason, from reading the source: `log_dir` is absolute too, and the config tried had it off already.
- **No per-core file** was written or changed.
- **The process** has the command name `retroarch`, and `.flatpak-info` names `org.libretro.RetroArch`.
- **Afterwards** the real `retroarch.cfg` was unchanged by checksum, and every file of the real `~/.var/app/org.libretro.RetroArch` by size and modification time.
- **AppImage and native:** not run. The official 1.22.2 AppImage was unpacked without running it: it holds `usr/bin/retroarch`, whose text has the version where the adapter reads it, and it ships with a `<name>.AppImage.home` folder beside it.

## Ryubing probe recipe

The Ryubing adapter's `probe_recipe` is this document applied, corrected by the runs below: no display, started as `Ryujinx --no-gui --list-input-ids <placeholder>` with `SDL_VIDEO_DRIVER=dummy`, and closed with SIGTERM. The placeholder names no file: the argument is required, and never opened.

Observed runs, 2026-12-20, on a CachyOS desktop (not SteamOS), by hand: no probe runner exists yet. The build was the official Canary 1.4.15 tarball, on scratch configs made from EmuDeck's shipped `Config.json`.

- **Isolation, proven first.** Every run was under `bwrap`: the system read-only, no network, no display, an empty decoy folder mounted at the real home's path, and `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` in a scratch folder. Before Ryubing started, a test write to each place landed in the scratch and decoy folders. No run wrote to the decoy home, and the machine had no `~/.config/Ryujinx` before or after.
- **`--no-gui` alone does not load the config.** The input argument is required (`Headless/Options.cs:449`; the same in the 1.3.3 and 1.4.0 source), so it prints its help and exits with code 0, leaving an old `Config.json` as it was. This corrects what #3 inferred, and the exit code does not tell.
- **`--no-gui --list-input-ids <placeholder>`** loads, migrates and saves the config before it lists the inputs. A version 70 file came back as version 73, with `audio_backend` changed from `SDL2` to `SDL3`. A second run changed nothing.
- **Without a video device it aborts** (exit code 134, `No available video device`), after the save. `SDL_VIDEO_DRIVER=dummy` cures it.
- **With the dummy driver it never exits by itself**: it was still running after 60 seconds, its inputs listed. SDL's event thread is the likely reason **(inferred)**.
- **SIGTERM**, sent to the `Ryujinx` process once the inputs were listed, ended it in under 0.1 seconds with exit code 143. The saved config was unchanged by the close.
- **What a save changes besides the migration:** a key Ryubing does not know is dropped, a missing `audio_volume` becomes 0, and a folder in `game_dirs` that does not exist is removed (which is itself enough to cause a save). A probe that cannot see the user's game folders will show that last one as a difference.
- **A config it refuses:** version 999 was renamed to `Config.json.<date>.invalid`. With `aspect_ratio = "16:9"` the headless start left the file as it was, not renamed: only the GUI start renames it (`Program.cs:357`). So an unchanged file does not prove that the config was read.
- **With a network** it would also download `gamecontrollerdb.txt` into its base folder at start (`SDL3Driver.cs:105`, read from the source; the runs had none).
- **The process** has the command name `Ryujinx` and the executable `<folder>/Ryujinx`.
- **AppImage, Flatpak and native:** not run.

## Limits

- Apart from the observed runs above, nothing was executed: no emulator, no Deck. Signal delivery into the Flatpak PID namespace, Qt/wx startup under headless gamescope, and the `WM_DELETE_WINDOW` close all need one on-device test.
- The SteamOS package list comes from one user's `pacman -Q` on 3.9.5 (a third-party gist), not from a Valve manifest. A user could have added packages; packages missing from that list are still very likely missing from the image. Valve publishes no image manifest that I found.
- Not checked: the Ryubing Flatpak wrapper (Flathub repo returned 403), Eden's AppImage AppRun (built in a separate CI repo), and the PCSX2 Flatpak's current manifest (the Flathub repo has not changed since 2024; it may be built elsewhere).
- The first-run table covers the dialogs named in the ticket plus the ones I found next to them (update checks, Eden keys). It is not an exhaustive audit of every modal each emulator can show.
