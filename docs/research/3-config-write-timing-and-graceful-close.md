# 3. When each emulator writes its config, and how to close it cleanly

Ticket: maxenceng/emukeep#3. Map: maxenceng/emukeep#1 (n127).

Question: does each v1 emulator rewrite or migrate its main config on load, on a settings change, or on clean exit? What closes it cleanly from a script, under a nested or headless display? A kill loses whatever the emulator writes at exit.

Method: I read the source at the commits below (shallow clones, 2026-12-09). I did not run any emulator. Every claim cites `file:line` at that commit. Behaviour that I inferred from the code but did not observe is marked **(inferred)**.

| Emulator | Repo | Commit |
|---|---|---|
| Cemu | github.com/cemu-project/Cemu | `fa7a265e03` |
| Dolphin | github.com/dolphin-emu/dolphin | `5ebf34ea80` |
| RetroArch | github.com/libretro/RetroArch | `bf38143786` |
| Azahar | github.com/azahar-emu/azahar | `8e98b4e63f` |
| PCSX2 (Qt) | github.com/PCSX2/pcsx2 | `8173f53ecc` |
| DuckStation | github.com/stenzek/duckstation | `16436dbc85` |
| Eden | git.eden-emu.dev/eden-emu/eden | `0ffa9605f4` |
| Ryubing | git.ryujinx.app/ryubing/ryujinx | `c2c26dee1a` |

## Summary table

"Start write" means the emulator writes its main config during startup even when nothing changed.

| Emulator | Main config | Start write / migration | On a settings change | On clean exit | SIGTERM | SIGINT | Other ways to close cleanly | Load config, then exit with no game | Nested or headless display |
|---|---|---|---|---|---|---|---|---|---|
| Cemu | `settings.xml` | Only on first start | Immediate full save | Full save of `settings.xml` (window and game-list state) | `_Exit(0)`: **no save** | same as SIGTERM | Close the window (WM_DELETE through `xdotool`/`wmctrl -c`); ExitApplication hotkey | No flag for it. Start it, then close the window | Needs a real X11/Wayland display (wxGTK); `xvfb-run` should work **(inferred)** |
| Dolphin (Qt) | `Dolphin.ini` + other INIs | No (one exception: first-run analytics ID) | Saved when the Settings window closes | `Config::Save()` always runs | Graceful `close()` | Graceful | `-b` batch quits when emulation stops (needs a game) | `dolphin-emu-nogui -p headless -e <bad path>` should init, fail to boot, then save and exit **(inferred)** | Forces `xcb`. `offscreen` triggers a blocking "Unknown Qt platform" dialog, so use `xvfb-run`; nogui `-p headless` needs no display |
| RetroArch | `retroarch.cfg` | Only creates the file if it is missing | Not saved (unless the user picks "Save Current Configuration") | Full rewrite when `config_save_on_exit=true` (the default) | Graceful quit, which saves | Graceful (a 2nd signal is `_exit`) | Network `QUIT` command (UDP 55355, off by default); `--max-frames=N`; quit hotkey | `--max-frames=N`, optionally with `video_driver = "null"` | Null video driver needs no display |
| Azahar | `qt-config.ini` | **Yes, every start** (`Reload()` runs `SaveValues()`) | Saved when Configure is accepted, and on game boot | `config->Save()` in `closeEvent`, plus a save in the destructor | **No handler**: default kill, no exit save | same as SIGTERM | Close the window (WM_DELETE) | No. Start it, then close the window | Qt; `xvfb-run` **(inferred)** |
| PCSX2 (Qt) | `PCSX2.ini` | Only if the file is missing, or `SettingsVersion` ≠ 1, which **shows a modal "reset all settings?" prompt** | Debounced save 1 s after the change | Pending save is flushed; `MainWindowGeometry` written | Graceful `requestExit` (1st signal) | Graceful (1st), `quick_exit` on the 2nd | `-batch` / `-nogui` (both need a game) | No (`-batch` with no game shows an error). Start it, then SIGTERM | Qt; `xvfb-run` or `offscreen` **(inferred)** |
| DuckStation | `settings.ini` | Only if the file is missing (it writes the controller section) | Debounced save 1 s after the change | Pending save is flushed; window geometry written | Graceful `requestExit(true)` (1st signal) | Graceful (1st), `quick_exit` on the 2nd | `-batch` / `-nogui` (need a game, or big picture) | No. Start it, then SIGTERM | Qt; `xvfb-run` or `offscreen` **(inferred)** |
| Eden | `qt-config.ini` | **Yes, every start** (`Reload()` runs `SaveValues()`) | Saved on Configure / `OnSaveConfig` | UI state in `closeEvent`; full save in the `QtConfig` destructor | Graceful `close()` | **`_exit(1)`: no save** | Close the window | No. Start it, then SIGTERM | Qt; `xvfb-run` **(inferred)**; has gamescope-specific code |
| Ryubing | `Config.json` | Only if the file is missing or **migrated** (saved right away). A version newer than the build supports: **the file is renamed and defaults are loaded** | Immediate save | Window size and position only (if `RememberWindowState`) | .NET `ProcessExit`, which **does not save config** | same as SIGTERM | Close the window | **Yes**: `--no-gui` with no file loads and migrates the config, then returns | `--no-gui` needs no window for this path **(inferred)**; the Avalonia GUI needs X11 (`xvfb-run`) |

## Per-emulator evidence

### Cemu
- Startup loads `settings.xml`. It saves only on first start, after the Getting Started dialog. Source: `src/gui/wxgui/CemuApp.cpp:276-325`.
- `GetConfigHandle().Save()` runs straight after each settings action: `GeneralSettings2.cpp:1303,2430`, `MainWindow.cpp:953-1117`, `HotkeySettings.cpp:177`, `wxGameList.cpp`.
- The wx GUI config is a child of `settings.xml`: `XMLChildConfig::Save()` saves the parent (`src/config/XMLConfig.h:483,498`). So `MainWindow::OnClose` → `SaveSettings()` → `g_wxConfig.Save()` rewrites the whole `settings.xml` at exit (`MainWindow.cpp:439-455,1343-1386`).
- SIGINT and SIGTERM both go to `handler_SIGINT`, which calls `_Exit(0)`. Its comment says: "Ideally should be exiting cleanly after saving settings but currently there's no clean exit pathway" (`src/Common/ExceptionHandler/ExceptionHandler_posix.cpp:138-158`). A signal therefore skips the exit-time save.
- The CLI has no batch or quit flag (`src/config/LaunchSettings.cpp:59-95`). There is an `ExitApplication` hotkey (`wxCemuConfig.cpp:118`).
- Controller profiles are separate files: `controllerProfiles/controllerN.xml` (`src/input/InputManager.cpp:95`).

### Dolphin
- `UICommon::Init` → `Config::Init` + `SConfig::Init` load the config (`Source/Core/UICommon/UICommon.cpp:126-145`).
- At shutdown, `UICommon::Shutdown` → `SConfig::Shutdown` deletes the instance, and the destructor calls `SaveSettings()` → `Config::Save()` (`Core/ConfigManager.cpp:74-89`). `MainWindow::~MainWindow` also calls `Config::Save()` (`DolphinQt/MainWindow.cpp:367`).
- During a session it saves on `SettingsWindow::closeEvent` (`DolphinQt/Config/SettingsWindow.cpp:214-217`).
- On first run it generates an analytics ID and saves it (`Core/DolphinAnalytics.cpp:109-117`). On first run it also shows the analytics permission prompt (`DolphinQt/Main.cpp:280-297`).
- Signals: SIGINT and SIGTERM go to `SignalDaemon` → `MainWindow::OnSignal()` → `close()`, a normal shutdown (`DolphinQt/MainWindow.cpp:143-158`).
- `-b/--batch` "Requires --exec or --nand-title" (`UICommon/CommandLineParse.cpp:114-116`). Batch with no game shows a modal error (`DolphinQt/Main.cpp:262-268`). In batch mode the app quits when emulation stops (`MainWindow.cpp:932`).
- `QT_QPA_PLATFORM` is forced to `xcb` when it is unset or Wayland (`DolphinQt/Main.cpp:167-174`). Any other platform name, such as `offscreen`, raises a `ModalMessageBox::critical("Unknown Qt platform")` (`MainWindow.cpp:162-177`). That blocks a script.
- `dolphin-emu-nogui` has `-p headless`. It handles SIGINT/SIGTERM cleanly (`DolphinNoGUI/MainNoGUI.cpp:290-301`).
  - With no game at all it prints help before loading the config (`:252-255`).
  - With a game path that fails to boot, it returns 1 after `UICommon::Init`. A scope guard then runs `UICommon::Shutdown`, which saves the config (`:271-309`, `Core/BootManager.cpp:48-52`). This gives a no-display "load, save, exit" probe **(inferred; not runnable on the Flatpak, which has no `dolphin-emu-nogui`: see "Observed: the Dolphin probe")**.

### RetroArch
- On start it creates `retroarch.cfg` only when the file is missing (`configuration.c:7950-7985`).
- At quit, `retroarch_main_quit_begin` runs `CMD_EVENT_MENU_SAVE_CURRENT_CONFIG` when `config_save_on_exit` is set (`retroarch.c:11410-11445,11543`). The default is `true` (`config.def.h:772`).
- `config_save_file` re-reads the existing file and writes every setting back (`configuration.c:10730-10753`).
- SIGINT/SIGTERM increment `unix_sighandler_quit` (`frontend/drivers/platform_unix.c:4740-4774`). The X11, Wayland and null video drivers report "not alive" (`gfx/common/x11_common.c:2419,2448`, `wayland_common.c:1766`, `gfx/video_driver.c:750`). `RUNLOOP_TIME_TO_EXIT` then ends the loop through the normal quit, which saves (`runloop.h:78`, `runloop.c:8751`). A 2nd signal calls `_exit(1)`, a 3rd calls `abort()`.
- `--max-frames=N` takes the same exit path (`runloop.h:78`). Frames are counted per video frame (`gfx/video_driver.c:9149`), so it should also work in the menu with no content **(inferred)**.
- Network command `QUIT` (`command.h:1378`) needs `network_cmd_enable` (default false, port 55355: `config.def.h:1870-1871`). `stdin_cmd_enable` also defaults to false.
- Caveat: settings passed through `--appendconfig` are held in memory, and a save-on-exit may write them into `retroarch.cfg` **(not verified)**. A probe should also append `config_save_on_exit = "false"`, or snapshot the file first.

### Azahar
- `QtConfig::Initialize` → `Reload()` → `ReadValues(); SaveValues(); // To apply default value changes` (`src/citra_qt/configuration/config.cpp:110-127,1512-1516`). Every launch rewrites `qt-config.ini`, which normalises and migrates it.
- The global config's destructor saves again (`config.cpp:25-29`). Config is also saved on game boot (`citra_qt.cpp:1659-1661`), after Configure (`:3172`) and in `closeEvent` (`:4331-4347`).
- `ConfirmClose` only prompts while a game runs and `confirm_before_closing` is set (`:4320-4329`).
- There is no SIGINT/SIGTERM handler anywhere in `src/` (grep finds only gdbstub constants). A signal kills the process with the default action: no exit save, and a pending QSettings sync may be lost.
- The CLI has no batch or quit flag (`citra_qt.cpp:296-401`).

### PCSX2 (Qt)
- Startup loads `PCSX2.ini`. If the file is missing, fails to load, or `UI/SettingsVersion` ≠ `SETTINGS_VERSION` (1), PCSX2 asks a modal "reset all settings to defaults?" question when the file exists, then writes defaults (`pcsx2-qt/QtHost.cpp:1368-1406`, `pcsx2/VMManager.cpp:153,552-582`).
- Changes go through `Host::CommitBaseSettingChanges`, which arms a 1000 ms single-shot save timer (`QtHost.cpp:60,1477-1495`).
- At exit the main window saves its geometry (`MainWindow.cpp:1063-1077,2705-2711`). `if (IsDirty()) Save()` then runs after `app.exec()` (`QtHost.cpp:2575-2588`).
- The first SIGINT/SIGTERM queues `MainWindow::requestExit(false)`. The second calls `quick_exit(1)` (`QtHost.cpp:2070-2114`).
- `-batch` and `-nogui` with no boot file show "Cannot use … because no boot filename was specified" (`QtHost.cpp:2213-2222,2381-2385`).

### DuckStation
- `Core::InitializeBaseSettingsLayer` loads `settings.ini`. It writes only when the file is missing, and then only the controller section (`src/core/core.cpp:266-300`).
- There is no longer a version reset. `SettingsVersion` only decides whether the setup wizard runs (`duckstation-qt/qthost.cpp:938-950`). A fresh config sets `SetupWizardIncomplete`, so the **setup wizard shows** on the next GUI start.
- Changes are saved after a 1000 ms debounce (`qthost.cpp:115,3163-3178`). `CoreThread::stop()` flushes a pending save at exit (`qthost.cpp:2178-2190`). `closeEvent` saves window geometry when no game runs (`mainwindow.cpp:3091-3100`).
- The first SIGINT/SIGTERM queues `requestExit(true)`, the second calls `quick_exit` (`qthost.cpp:3215-3242`). Because `allow_confirm=true`, a confirm dialog may appear if a game is running.
- `-batch`/`-nogui` with no boot file error out unless big picture is on (`qthost.cpp:3507-3519`).

### Eden
- `Config::Reload()` → `ReadValues(); SaveValues(); // To apply default value changes` (`src/frontend_common/config.cpp:883-887`). Every launch rewrites `qt-config.ini`.
- `QtConfig::~QtConfig` saves all values for the global config (`src/qt_common/config/qt_config.cpp:60-64`). `MainWindow::closeEvent` writes UI state and hotkeys (`src/yuzu/main_window.cpp:10546-10585`). `OnSaveConfig` → `SaveAllConfigValues` (`:3025-3039,9140`).
- Signals (`main_window.cpp:7725-7760`):
  - SIGTERM is routed through a socketpair to `MainWindow::close`, a graceful shutdown.
  - **SIGINT calls `_exit(1)`**, so only SIGTERM saves.
- On first start, when the Eden config dir does not exist, a modal migration prompt offers to import from yuzu-family dirs (`src/yuzu/user_data_migration.cpp:26-36`). Use a pre-seeded scratch dir.
- The CLI goes through `Core::ParseLaunchParams`. No game means the GUI simply stays open (`main_window.cpp:945-972`).
- `yuzu_cmd` (eden-cli) uses a separate `sdl2-config.ini` (`frontend_common/config.cpp:55-61`), so it does not exercise `qt-config.ini`.

### Ryubing
- `Program.ReloadConfig`:
  - Missing file: defaults are saved.
  - Otherwise: `ConfigurationFileFormat.TryLoad` → `ConfigurationState.Load` (`src/Ryujinx/Program.cs:316-345`).
- `Load` runs each migration whose version is above the file's, and saves immediately if anything migrated (`Systems/Configuration/ConfigurationState.Migration.cs:26-55,224-230`). `CurrentVersion = 73` (`ConfigurationFileFormat.cs:22`).
- If the file version is `< 0` or newer than the build supports, `RenameInvalidConfigFile` renames it and defaults are loaded (`Migration.cs:31-38`, `ConfigurationFileFormat.cs:547`). **A downgrade moves the user's config aside.**
- Every UI change calls `ToFileFormat().SaveConfig` immediately (`UI/ViewModels/*.cs`, `UI/Windows/MainWindow.axaml.cs:698`).
- At close, `OnClosing` saves window size and position only if `RememberWindowState` (`MainWindow.axaml.cs:599-643,474-490`).
- SIGTERM: the .NET runtime raises `ProcessExit` → `Program.Exit()`, which only shuts down Discord, timers and the logger (`Program.cs:256,493-499`). The process exits without `OnClosing`, so window state is not saved and nothing else is lost.
- `--no-gui` (or `nogui`) → `HeadlessRyujinx.Entrypoint` (`Program.cs:166,182-185`). There, `ReloadConfig()` loads, migrates and saves. Then, with no input file, it logs "Please provide a file to load" and returns (`Headless/HeadlessRyujinx.cs:98-135,170,220-224`). This is a clean "load and migrate, then exit" probe that needs no window **(inferred, verify)**.
  - SDL3 `InputManager` is created before that check (`:181`), so SDL must initialise without a display. It probably does, with the dummy video driver **(inferred)**.

## Observed: the Dolphin probe

Run once on 2026-12-10 against the user Flatpak of Dolphin 2609b, on a scratch user dir. The real
app dir (`~/.var/app/org.DolphinEmu.dolphin-emu`) was compared before and after by a hash of every
file's mtime, size and name, and did not change.

1. **The inferred recipe cannot run on the Flatpak.** `flatpak run --command=dolphin-emu-nogui
   org.DolphinEmu.dolphin-emu -p headless ...` fails before Dolphin starts (`bwrap: execvp
   dolphin-emu-nogui: No such file or directory`, exit 1). The Flatpak's `/app/bin` holds
   `dolphin-emu`, `dolphin-emu-wrapper`, `dolphin-tool`, `libevdev-tweak-device`, `mouse-dpi-tool`
   and `touchpad-edge-detector`: only the Qt build. The recipe therefore follows what was observed
   next, not the inference. A native install may have the no-GUI build, but one recipe for both
   kinds is simpler and was the one that ran.
2. **The Qt build runs in a nested headless display.** Command shape, with `$SCRATCH` a fresh temp
   dir that was also granted to the sandbox (the sandbox's `host` access is read-only):

   ```
   gamescope --backend headless -W 800 -H 600 -- \
     flatpak run --filesystem=$SCRATCH --command=dolphin-emu \
     org.DolphinEmu.dolphin-emu -u $SCRATCH/user
   ```

   `-u` takes the legacy layout (`$SCRATCH/user/Config/*.ini`). `--command=dolphin-emu` skips
   `dolphin-emu-wrapper`, so the process the host sees is Dolphin itself and its PID is the one to
   signal. The scratch `Config/Dolphin.ini` was seeded with `[Analytics] PermissionAsked = True` and
   `Enabled = False`, so no prompt waited.
3. **Dolphin wrote on start, not only on exit.** One second after the start Dolphin's process was up, and eight
   seconds after it the scratch dir already held `Config/Dolphin.ini` (the seed plus a generated
   analytics `ID`, 89 bytes), `GBA.ini`, `GCKeyNew.ini`, `GCPadNew.ini`, `WiimoteNew.ini`,
   `FreeLook*.ini`, `Qt.ini` (174 bytes), `Wii/shared2/sys/SYSCONF` and empty `GFX.ini`,
   `Logger.ini`, `DSUClient.ini`, `RetroAchievements.ini`. This is a fresh dir, so these are
   first-run files; the inferred "writes nothing on start" holds only for a config that exists.
4. **SIGTERM to Dolphin's own PID saved and exited cleanly.** `kill -TERM` of the `dolphin-emu` host
   PID: the process was gone within 502 ms. `Config/Dolphin.ini` then held 342 bytes (it gained
   `[NetPlay]` and `[SDL_Hints]`), `Logger.ini` 945 bytes and `Qt.ini` 6562 bytes: the exit-time
   `Config::Save()` ran. The seeded `Analytics` keys were kept. gamescope exited 0 once its
   client had; the whole run took 11.5 s, 8 of them the wait before the signal.
5. **Recipe:** start `dolphin-emu` (the Qt build, by its own name) on a scratch user dir in a nested
   display, seeded with `Analytics/PermissionAsked = True` and `Analytics/Enabled = False`, close it
   with SIGTERM to its own PID, and read the config after. The Flatpak's sandbox does not pass a
   signal from `flatpak run`, so the PID is the process's, not `flatpak run`'s.

Not observed: an exit status of Dolphin itself (it is not the shell's child here), and a probe with
a game.

## Observed: the PCSX2 probe

Run on 2026-12-11 with the v2.9.219 AppImage, on a scratch config under headless gamescope. What was
observed, and nothing beyond it:

1. With `[UI] SettingsVersion = 1`, `[UI] SetupWizardIncomplete = false` and
   `[AutoUpdater] CheckAtStartup = false` seeded, PCSX2 starts with no prompt.
2. SIGTERM to the `pcsx2-qt` process ends it with exit 0.
3. The AppImage's process command name is `AppRun`, so the process to signal is found by the
   executable it runs, not by its name.
4. An existing `PCSX2.ini` is not filled in with defaults.

Recipe: nested display, SIGTERM, those three seeds.

## Observed: the DuckStation probe

Run on 2026-12-11 with the 0.1-13119 AppImage, on a scratch config and home under headless
gamescope. What was observed, and nothing beyond it:

1. SIGTERM to `duckstation-qt` ended it in about 0.1 s. The exit code was not captured.
2. The AppImage's process command name is `AppRun`.
3. With only the two seeds of #20 (`[Main] SetupWizardIncomplete = false` and
   `[AutoUpdater] CheckAtStartup = false`), `settings.ini` was unchanged and no main window
   geometry was saved.
4. With `[Main] NoDesktopFile = true` added, the geometry was saved on exit. The cause is
   `QtHost::CheckDesktopFile`, which asks whether to create a launcher shortcut.

Recipe: nested display, SIGTERM, those three seeds.

## What this means for emukeep

1. **`apply` must run with the emulator closed, and must check for that.** Six of eight rewrite the whole file at clean exit: Cemu, Dolphin, RetroArch (default), Azahar, Eden and PCSX2/DuckStation (pending flush). Ryubing writes window state only. An open emulator overwrites `apply`'s edits when it exits.
2. **Some emulators rewrite on every start.** Azahar and Eden always do (Read+Save on load). Ryubing does when migrating, and PCSX2 on a version reset. `check-update` can therefore detect renamed, dropped or reset keys by **diffing the scratch config after a start**; no exit-time write is needed. For Dolphin, Cemu, RetroArch and DuckStation the diff needs a clean exit, because a plain start writes nothing.
3. **Graceful-close recipe per emulator:**
   - SIGTERM is safe for Dolphin, RetroArch, PCSX2, DuckStation and Eden. Never SIGINT for Eden.
   - Cemu and Azahar need a window-close event (`xdotool search --pid … windowclose`, `wmctrl -c`, or XDG close under the nested display). SIGTERM loses their exit save.
   - Ryubing: SIGTERM is fine, or use `--no-gui` without a file.
4. **Headless probes that need no window:**
   - `Ryujinx --no-gui` (no file)
   - `dolphin-emu-nogui -p headless -e <invalid>` (not on the Flatpak: see "Observed: the Dolphin probe")
   - `retroarch --appendconfig <null-drivers.cfg> --max-frames=N`

   Everything else needs a nested X server (`xvfb-run`, or gamescope's headless backend) plus a scripted close.
5. **Blocking modals to pre-empt in the scratch dir:**
   - PCSX2 settings-version reset prompt
   - DuckStation and PCSX2 setup wizards (fresh config)
   - Dolphin analytics prompt (`Analytics/PermissionAsked`)
   - Eden migration prompt (missing config dir)
   - Cemu Getting Started dialog (missing `settings.xml`)
   - Dolphin's "Unknown Qt platform" error under `offscreen`

   A probe should seed these keys and files, and set a timeout that kills on hang.
6. **Ryubing downgrade hazard:** a `Config.json` from a newer build is renamed and replaced by defaults. `check-update`'s rollback path must restore the backup.

## Limits

- Nothing was executed, except the Dolphin probe above. Rows marked inferred, especially the headless probes and `xvfb-run`/`offscreen` behaviour, need one test run per emulator.
- I did not check how Flatpak's `flatpak run` passes SIGTERM to the sandboxed process, or AppImage wrapper scripts.
- Per-game and controller-profile files (Dolphin `GCPadNew.ini`, Cemu `controllerProfiles/`, PCSX2/DuckStation input profiles) have their own save points. I only noted them in passing.
