# 52: How each system's game, update and DLC is installed for its emulator

Ticket: maxenceng/emukeep#52. Researched 2026-12-09 against source code and first-party docs. Reference implementation: the user's `~/.local/share/emucfg/emu_import.py` and `docs/IMPORT.md` (read-only). No game tools were downloaded or run.

Sources were read at these commits (shallow clones, read only):

| Project | Repo | Commit | Licence |
|---|---|---|---|
| Eden | github.com/eden-emulator/mirror | `3c303d6` (2026-12-09); last tag `v0.2.1` (2026-06-01) | GPL-3.0-or-later |
| RPCS3 | github.com/RPCS3/rpcs3 | `10714e5` (2026-12-09) | GPL-2.0 |
| shadPS4 | github.com/shadps4-emu/shadPS4 | `547a7f5` (2026-12-09); last release `v.0.21.0` (2026-10-30) | GPL-2.0-or-later |
| Cemu | github.com/cemu-project/Cemu | `fa7a265` (2026-12-05) | MPL-2.0 |
| ES-DE | gitlab.com/es-de/emulationstation-de | `003f1440` (2026-12-07) | MIT |
| EmuDeck | github.com/dragoonDorise/EmuDeck | `ef32537` (2026-12-09) | GPL-3.0 |
| nsz | github.com/nicoboss/nsz | `9223a3a`, release 5.0.0 | MIT |

## Answer in short

- **None of the four emulators has a headless install command except RPCS3.** RPCS3 has `--installpkg`. Eden, shadPS4 and Cemu are all "put the files in the right folder" systems. That suits emukeep: a game import is mostly moving files into a layout the emulator scans.
- **Two upstream changes make parts of the reference script unnecessary, but only on builds newer than the user's:**
  - Eden master reads block-compressed `.nsz`/`.xcz` natively, for both games and external content (2026-10-26). This is not in tagged `v0.2.1`, so `nsz -D` is still needed on the Flathub stable build.
  - RPCS3 master boots `.iso` directly, including encrypted Redump ISOs when a `.dkey`/`.key` with the same name sits next to the ISO or in `<config>/data/redump/` (ISO since 2026-01, encrypted since 2026-04-10). On a current RPCS3, PS3Dec and extracting the ISO are optional.
- **ES-DE launches by serial for PS3 and PS4 with its stock configuration.** It uses a `<Title>.ps3` or `.ps4` text file holding the serial (`%INJECT%`), with the *RPCS3 Game Serial* or *shadPS4 Game Serial* alternative emulator. This could replace the reference script's symlinks and its `shadps4-run.sh` realpath trick. Wii U has no serial method in ES-DE. The user's `.wiiu` title-ID file needs a custom `es_systems.xml` entry, and so would native `.nsz`.
- **The external tools are legally sensitive to different degrees** (see section 7). 7-Zip, nsz and ZArchive are clean tools. PS3Dec and the PS4 fPKG extractor only exist to handle decrypted or fake-signed copies. Nintendo DMCA'd the Eden *Releases* repo on GitHub in 2026.

## 1. Switch (Eden)

### Base games
- ES-DE `switch`: `<path>%ROMPATH%/switch</path>`, extensions `.nca .nro .nso .nsp .xci` (no `.nsz`/`.xcz`). The default command is `%EMULATOR_EDEN% -f -g %ROM%` (`resources/systems/linux/es_systems.xml` L2171-2176). The user's override is identical apart from an `%INJECT%=%BASENAME%.esprefix`.
- Eden launch flags come from `getopt_long`: `-g/--game`, `-f/--fullscreen`, `-p/--program`, `-u/--user`, `-c/--config`, `-i/--input-profile`, plus `-qlaunch`/`-hlaunch`/`-setup` (`src/core/launch_params.cpp` L27-47). There is **no install or import flag**.
- NSZ/XCZ: `src/core/loader/loader.cpp` maps the `nsz` and `xcz` extensions to `FileType::NSZ`/`XCZ` and opens them as NSP/XCI. A PFS0-shaped `.xcz` falls back to NSP (L85-100, L188-193). This landed in commit `58968bd12` "[core] Support block-compressed NSZ and XCZ (#4552)" on 2026-10-26, which is 393 commits after `v0.2.1`. **Only block-compressed NCZ is supported.** `ProcessNSP` skips solid `.nsz` (made without `-B`) with "Eden only supports block-compressed NCZ" (`src/core/file_sys/registered_cache.cpp` ~L1466-1478).
- The user has Flathub `dev.eden_emu.eden` 0.2.1 installed, so the reference script's decompression (`nsz -D -o <dir> <file>`) is still required there.

### Updates and DLC: external content folder vs NAND
- `Settings::values.external_content_dirs` (`src/common/settings.h` L925) is persisted by the Qt frontend as the array `external_content_dirs` with a `path` per entry (`src/qt_common/config/qt_config.cpp` L234-239, L459-462). The UI path is Settings → General → External Content (desktop), added in v0.2.0-rc1 per the [release notes](https://newreleases.io/project/github/eden-emulator/Releases/release/v0.2.0-rc1).
- `ExternalContentProvider::ScanDirectory` walks the folders **recursively**. It treats `nsp`/`nsz`/`xcz` as NSP and `xci` as XCI (`registered_cache.cpp` ~L1438-1463). So subfolders per game are fine, and on master `.nsz` updates and DLC can stay compressed.
- **Several update versions can coexist.** `ListUpdateVersions` sorts them newest first (`registered_cache.cpp` L1556-1566). `PatchManager` takes the first version that is not disabled per game (`src/core/file_sys/patch_manager.cpp` ~L213-226, L297-305). So "keep only the newest update" is a disk-space choice, not a correctness requirement: Eden already picks the newest by default.
- NAND install is GUI only: *File → Install files to NAND* (`MainWindow::OnMenuInstallToNAND` → `ContentManager::InstallNSP`, `src/yuzu/main_window.cpp` L8817-8890). Nothing on the command line triggers it, so emukeep should use the external content folder, as the reference does.
- Known issue (user report, not fixed upstream as far as found): with very many files in one external folder, loading fails and the game list can go blank ([eden-emulator/Issue-Reports #379](https://github.com/eden-emulator/Issue-Reports/issues/379)).

### Telling base, update and DLC apart
- The reference derives the title ID from `[01…]` in the filename or from the `.tik` name in the PFS0 string table. The suffix `000` means base, `800` update, anything else DLC. This matches the Switch title-ID scheme Eden uses (`GetUpdateTitleID` = base | 0x800). The version comes from `[vNNN]` in the filename only. A file with no version tag counts as v0, so replacing updates can go wrong for badly named files. Reading the CNMT would be more reliable, but needs keys.

### nsz tool
- [nicoboss/nsz](https://github.com/nicoboss/nsz) README: keys come from `prod.keys`/`keys.txt` in `$HOME/.switch/`, `$XDG_CONFIG_HOME/nsz/` or `$HOME/.config/nsz/`, or from `--keys`. It is MIT licensed, including the NUT-derived code (`LICENSE.md`). It needs the user's console keys, so it is sensitive in the same way as the emulator itself, but it is not a circumvention tool on its own.

## 2. PS3 (RPCS3)

### PSN `.pkg` + `.rap`
- The CLI options are declared in `rpcs3/rpcs3.cpp` L391-425: `--installpkg <path>`, `--installfw <path>`, `--headless`, `--no-gui`, `--decrypt`, and others.
- Install handling (`rpcs3.cpp` L1144-1187):
  - With the GUI application, `--installpkg` opens the main window and installs there. `--no-gui` + `--installpkg` is a fatal error ("Cannot perform installation in no-gui mode!").
  - **With `--headless`** (`create_application` returns a `headless_application`, L443-451), it calls `main_window::InstallPackages(nullptr, {path})` and then `return 0`. **The exit code is always 0**, so the caller must check the result itself. The reference already does this by checking `dev_hdd0/game/<serial>/PARAM.SFO`.
  - The reference script runs the AppImage *without* `--headless`, so a GUI window opens. Its 3600 s timeout is the only safeguard.
- `InstallPackages` (`rpcs3qt/main_window.cpp` L810-928):
  - If the path is a **directory**, it recurses over its entries.
  - It copies every `.rap` and `.edat` into `dev_hdd0/home/<user>/exdata/<name>.<ext>` first (`InstallFileInExData`, L769-807; files under 0x10 bytes are rejected). Then it installs the `.pkg` files.
  - So `rpcs3 --headless --installpkg <dir-with-pkg-and-rap>` does what the reference does by hand.
- Install destination (`Crypto/unpkg.cpp` `get_install_path`, L860-900): `dev_hdd0/game/<TITLE_ID>/` by default. Licence packages go to `home/<user>/exdata/`, themes to `theme/`, and so on. Updates and DLC for a game share its `game/<TITLE_ID>` folder. `<user>` is `Emu.GetUsr()`, default `00000001`.
- The `dev_hdd0` location comes from `vfs.yml`. EmuDeck's template is `/dev_hdd0/: $(EmulatorDir)dev_hdd0/` (`configs/rpcs3/vfs.yml`), which EmuDeck rewrites to `storage/rpcs3/dev_hdd0`. emukeep has to read `vfs.yml` and should not hard-code the path.

### Disc games: folders and ISOs
- Folder dumps keep the Blu-ray layout (`PS3_GAME/PARAM.SFO`, `PS3_GAME/USRDIR/EBOOT.BIN`) and are launched by directory.
- **Native ISO boot** came in a series of commits from 2026-01-09 ("ISO: Add ISO reader code and ISO device"). `Emulator` accepts `.iso` wherever it accepts a game path (`Emu/System.cpp`, `is_iso_file` call sites).
- **Encrypted Redump ISO** support landed in `110c786d8` "Add support to encrypted ISO" (2026-04-10). Key mismatch reporting followed in `d35fda70e` (2026-09-29). `Loader/ISO.cpp` L460-495 `check_type` looks for the key in this order:
  1. `<iso stem>.dkey`, then `<iso stem>.key` next to the ISO
  2. `<config>/data/redump/<stem>.dkey|.key`
  3. as a fallback, every key file in `data/redump/`, kept if it decrypts the magic blocks (L380-420)
- `get_redump_key_dir()` = `fs::get_config_dir() + "data/redump/"` (`Emu/system_utils.cpp` L256-293). A wrong or missing key gives `disc_key_invalid`/`disc_key_missing` at boot (`System.cpp` L1173-1196).
- Implication: on an RPCS3 build after 2026-04-10, emukeep can drop the ISO, with the `.dkey` renamed to the ISO's stem, into `roms/ps3/`. No PS3Dec, no 2x scratch space and no extraction are needed. The reference's PS3Dec path only needs to stay for older builds. Which build the user's `~/Applications/rpcs3.AppImage` is was not checked, because it was not run.
- PS3Dec ([al3xtjames/PS3Dec](https://github.com/al3xtjames/PS3Dec), last push 2018) is "PS3Dec r5 by red_meryl" from the k3y forums, rebuilt with mbedTLS. Usage: `PS3Dec <d|e> <3k3y|d1|key> [key] in [out]`. **The repo has no licence file.** The AUR package `ps3dec-git` declares WTFPL, but that is the packager's claim only.

### How ES-DE expects PS3 entries (USERGUIDE "Sony PlayStation 3")
- `ps3`: `<path>%ROMPATH%/ps3</path>`, extensions `.desktop .iso .ps3 .ps3dir` (es_systems.xml L1755-1762). Commands:
  - *RPCS3 Shortcut* (`.desktop`)
  - *RPCS3 Game Serial*: `%EMULATOR_RPCS3% --no-gui %RPCS3_GAMEID%:%INJECT%=%BASENAME%.ps3`
  - *RPCS3 Directory*: `--no-gui %ROM%`
  - *RPCS3 ISO*
- **Serial files**: `<Title>.ps3` holds the serial, e.g. `NPUB30133`. RPCS3 resolves the `%RPCS3_GAMEID%:` boot prefix (`Emu/System.h` L158) through `dev_hdd0/game` and `games.yml`. The guide recommends serial files or shortcuts for HDD/pkg games: "launching as directories also doesn't work for HDD/pkg games unless you symlink".
- **Directories**: disc folders renamed `<Title>.ps3`, or on desktop "a symlink instead … only the symlink needs to have the .ps3 extension". This is what the reference does for both pkg and disc games. It works with *RPCS3 Directory (Standalone)*.
- **ISO**: `~/ROMs/ps3/Minecraft.iso` with *RPCS3 ISO (Standalone)*.

## 3. PS4 (shadPS4)

### Folder layout and how shadPS4 finds things
- Game lookup: `-g/--game <path or ID>` (`src/main.cpp` L87-88). An ID is looked up in each configured game install directory with `Common::FS::FindGameByID`:
  - first at depth 0, then at depth 5 (`main.cpp` L233-264)
  - a match is a directory **named exactly the ID** with `sce_sys/param.sfo` and `eboot.bin`, or a `.zar` archive holding `sce_sys/param.sfo` (`src/common/path_util.cpp` L202-260)
- Updates: `<game root>-UPDATE`, falling back to `<game root>-patch`. Mods go in `-mods`. Each can be a folder or a `.zar` (`src/core/file_sys/fs.cpp` L51-73, L145-147, L234-237).
  - The overlay is found next to the *game root path that was resolved*. That is why the reference's `shadps4-run.sh` calls `realpath` on its symlink.
  - Launching with `-g CUSAxxxxx` resolves the real install directory, so it avoids the problem altogether.
- DLC (`src/core/libraries/app_content/app_content.cpp`):
  - The addon root is `EmulatorSettings.GetAddonInstallDir()`, default `<user dir>/addcont` (`emulator_settings.cpp` L223-228).
  - The folders scanned are `<addon root>/<TITLE_ID>` plus `<addon root>/<service title id>` for linked `SERVICE_ID_ADDCONT_ADD_n` entries (L536-556).
  - Every subfolder or `.zar` inside is read through its `sce_sys/param.sfo`. It must have `CATEGORY` `ac` and a `CONTENT_ID` whose suffix is the entitlement label (L384-440). **The subfolder name doesn't matter.**
  - Licence-only entitlements are read from `<licenses dir>/<service_id>.idx/.rif` if present (L469-490).
- `.zar` (ZArchive, Cemu's container format) is supported for games, overlays and DLC since "Abstract FS (#4749)" (2026-07-28). It is in v.0.21.0.
- Settings: shadPS4 now keeps settings in `<user dir>/config.json`. On first start it migrates `config.toml` (`emulator_settings.cpp` L299, L374-424). The keys involved are `General.install_dirs` and `General.addon_install_dir`. EmuDeck's template still writes the old `config.toml` keys `installDirs = [".../storage/shadps4/games"]` and `addonInstallDir = ".../storage/shadps4/dlc"` (`configs/shadps4/config.toml` L56, L63). It also creates `storage/shadps4/{games,dlc}` (`functions/EmuScripts/emuDeckShadPS4.sh` L112-116). So the reference layout matches EmuDeck: games in `storage/shadps4/games/CUSAxxxxx`, `CUSAxxxxx-UPDATE` beside them, and DLC in `storage/shadps4/dlc/CUSAxxxxx/<label>`.
- CLI flags `--add-game-folder <dir>` and `--set-addon-folder <dir>` write these settings (main.cpp L113-114, L178-187). emukeep could call them, or write the settings through its config adapter.

### `.pkg` extraction
- shadPS4 no longer installs packages. Its PKG installer was removed in 2025: "Remove PKG icon from PKG installer remains (#3549)" (2025-09-07), and no `pkg` sources remain in the tree.
- The reference uses `ps4-pkg-tool` from [xXJSONDeruloXx/ps4-pkg-tools](https://github.com/xXJSONDeruloXx/ps4-pkg-tools). It is GPL-2.0 and "uses the core PKG extraction and decryption functionality from the shadPS4 emulator project". CLI: `ps4-pkg-tool <pkg> [out]` and `--dir <dir> [out]`. The AUR package `ps4-pkg-tools-git` (GPLv2) was last updated 2026-01-18.
- It only works on **fake-signed packages (fPKG)**. Retail PSN packages need console keys it doesn't have. fPKGs are almost only made by repackaging dumped games. Of all the tools here, this is the most legally sensitive one.

### How ES-DE expects PS4 entries (USERGUIDE "Sony PlayStation 4")
- `ps4`: `<path>%ROMPATH%/ps4</path>`, extensions `.bin .desktop .ps4` (es_systems.xml L1767-1775). Commands:
  - *shadPS4 Shortcut*
  - *shadPS4 Game Serial*: `%EMULATOR_SHADPS4% -g %INJECT%=%BASENAME%.ps4`
  - *shadPS4 eboot.bin*
  - *[GUI]* variants with `-d -g`
- The guide recommends installing games *outside* the ROMs tree, because the scan is slow with thousands of files, and using serial files: `Sonic Mania.ps4` containing `CUSA07010`.
- The user's setup is a custom system with `.ps4` symlinks and `shadps4-run.sh`. It works, but a serial file plus the stock *Game Serial* command now does the same, with no symlink or realpath wrapper.

## 4. Wii U (Cemu)

### Formats Cemu reads directly
- `TitleInfo::TitleDataFormat` (`src/Cafe/TitleList/TitleInfo.h` L136-145) defines these formats:
  - `HOST_FS`: folder with `code/ content/ meta/`
  - `WUD`: `.wud`/`.wux`
  - `WIIU_ARCHIVE`: `.wua`
  - `NUS`: `title.tmd` + `.app` + `title.tik`
  - `WUHB`
- Key requirements: `.wud`/`.wux` need the disc key in `keys.txt` (`DISC_KEY_MISSING`). NUS needs `title.tik` (`TITLE_TIK_MISSING`) (`Filesystem/FST/FST.h` L34-35, `FST.cpp` L231-235, L424). `keys.txt` sits in the user data path (`FST/KeyCache.cpp` L63).
- **Correction to the reference:** it rejects encrypted NUS dumps ("convert them in Cemu first"). Cemu lists and boots NUS folders from its game paths directly, and only prefers a non-NUS copy when both have the same version (`GameInfo.h` `IsPrioritizedVersionOrFormat`).

### Where base, update and DLC can live
- `CafeTitleList` scans the configured game paths recursively and the MLC:
  - `ScanGamePath`: known file extensions, plus any folder holding `code`, `content` and `meta`, and `title.tmd` (`TitleList.cpp` L350-411)
  - `ScanMLCPath`: `mlc/usr/title/<hi>/<lo>` with 8-hex-digit names, plus `sys/title/00050010`/`00050030` (L276-288, L415+)
- A `.wua` may contain several titles. Each top-level folder must be named `<16-hex titleid>_v<decimal version>`, with no leading zero (`TitleInfo::ParseWuaTitleFolderName`, `TitleInfo.cpp` L143-170; `AddTitleFromPath` L215-245).
- At launch, `GetGameInfo` takes **the highest version from any source** (game path, MLC or `.wua`) for:
  - the base `00050000xxxxxxxx`
  - the update `0005000Exxxxxxxx`
  - the DLC `0005000Cxxxxxxxx`
  
  (`TitleList.cpp` L630-676). Only the first AOC title is mounted ("todo - support for multi-title AOC", `CafeSystem.cpp` L798-809). So **an update or DLC does not have to be in the MLC**. A decrypted update folder in a game path works too. MLC install is the conventional choice because Cemu's own *Install game title, update or DLC* does exactly that: it copies `code/content/meta` to `ActiveSettings::GetMlcPath(titleInfo.GetInstallPath())` (`gui/wxgui/GameUpdateWindow.cpp` L33-127, L197-232). That menu is GUI only.
- **There is no CLI install.** Cemu's options are `-g/--game <path>`, `-t/--title-id <hex>` (overridden by `-g`), `-m/--mlc <dir>`, `-f/--fullscreen`, `-a/--account`, `-u`, `--cos-mounts`, and a disc extractor `-e … -p …` (`src/config/LaunchSettings.cpp` L59-89, L139-175, L240-300). `-t` only finds titles that are already in the title list, from the MLC or game paths.
- The *Convert to compressed Wii U archive (.wua)* converter is GUI only. The format is ZArchive. [Exzap/ZArchive](https://github.com/Exzap/ZArchive) (MIT-0) ships a `zarchive` CLI that packs a folder (`src/main.cpp`). So emukeep could build a single `.wua` holding base, update and DLC, with folders named `<tid>_v<ver>`, without Cemu. That would give a plain ES-DE entry instead of the `.wiiu` + `cemu -t` workaround. This is an inference from the format code and was not tested.
- EmuDeck points Cemu's `mlc_path` at `roms/wiiu/mlc01` (`functions/EmuScripts/emuDeckCemu.sh` L197-210) and links saves from `mlc01/usr/save`. This matches the reference's `WIIU_MLC`.

### How ES-DE expects Wii U entries
- Upstream `wiiu`: `<path>%ROMPATH%/wiiu</path>`, extensions `.elf .rpx .tmd .wua .wud .wuhb .wux`, command `%EMULATOR_CEMU% -g %ROM%` (es_systems.xml L2403-2408). The USERGUIDE prefers `.wua` made in the Title Manager. Its other method is unpacked `code/content/meta` folders, where you browse to the `.rpx`.
- EmuDeck uses `%ROMPATH%/wiiu/roms`. The user's override adds `.wiiu` and routes through `cemu-run.sh` (`-t <tid>` for `.wiiu`, `-g` otherwise). The `.wiiu` title-ID file has **no upstream ES-DE equivalent**, so emukeep must own that `es_systems.xml` override if it keeps the method.

## 5. ES-DE and EmuDeck: what they already provide
- ES-DE's built-in *game importer* "is not really intended for emulated games". It is for native apps, Steam and `.desktop` shortcuts, driven by `es_import_rules.xml` (USERGUIDE "Game importer", L1199-1222). ES-DE does not extract archives, decompress anything or install anything into emulators. It only defines entry layouts: serial files, directories-as-files, shortcuts and ISO.
- EmuDeck's only conversion tool is the zenity "CHD/RVZ/CSO/XISO" compressor (`tools/chdconv/chddeck.sh`). It has no nsz, pkg, PS3Dec or `.wua` handling. EmuDeck's contribution is the folder layout: `storage/shadps4/{games,dlc}`, `storage/rpcs3/dev_hdd0` through `vfs.yml`, `roms/wiiu/mlc01`, and Eden firmware links (`emuDeckEden.sh` L154). emukeep's import is therefore new functionality and has to read those paths from each emulator's own configuration.

## 6. Archives (zip / 7z / rar, multi-part)
- [7-Zip history](https://www.7-zip.org/history.txt) dates the relevant features:

| 7-Zip version | Date | What it added |
|---|---|---|
| 2.30 | 2003 | multivolume RAR and split archives |
| 4.58 | 2008 | old-style RAR volume names (`.r00`, `*.001`) |
| 15.06 | 2015 | RAR5 |
| 16.02 | 2016 | multivolume ZIP (`.z01 … .zip`) |
| 26.06 | 2026-11 | better handling of files from Linux `split` |

  You open the first volume (`.part1.rar`, `.rar`, `.7z.001`, `.zip`) and 7-Zip finds the rest. The installed `7zip 26.06` covers everything the reference handles with one `7z x`.
- Gap in the reference: its `LATER_PART` regex covers `.zNN` parts, but `ARCHIVE` treats `.zip` as a standalone archive. For a spanned zip, `.zip` is the *last* file written, so the "every part has settled" check matters most here. It works today only because `archive_parts` also matches `.z01`.
- Licences ([7-Zip license.txt](https://www.7-zip.org/license.txt)): LGPL-2.1+, some BSD parts, and an **unRAR restriction**: "The unRAR sources cannot be used to re-create the RAR compression algorithm". Extraction through the system `7z` binary is fine. emukeep must not bundle unRAR code in a way that implies a RAR creator. A pure-Rust option would be the `zip` and `sevenz-rust` crates, with RAR still going through the system `7z`/`unrar`.

## 7. Legal and licensing sensitivity of each tool (input for #56)

| Tool | Licence | Sensitivity |
|---|---|---|
| 7-Zip (`7z`) | LGPL-2.1+ / BSD, unRAR restriction | Low. General-purpose. Call the system binary, don't bundle it. |
| ZArchive `zarchive` | MIT-0 | Low. Generic archive format by Cemu's author. |
| nsz | MIT | Medium. Needs the user's Switch `prod.keys`. It handles copies of the user's own dumps. Nintendo's 2026 DMCA notice against Switch emulators cites TPM circumvention (`github/dmca` `2026/02/2026-02-12-nintendo.md`, which includes `eden-emulator/Releases`). nsz itself was not named. |
| PS3Dec (al3xtjames) | **none in repo** (AUR says WTFPL) | Medium to high. It decrypts disc images with a disc key. Its only use is decrypting copies. Licence unclear, unmaintained since 2018. RPCS3 master now makes it unnecessary. |
| ps4-pkg-tool | GPL-2.0 (from shadPS4 code) | High. It only extracts fake-signed (fPKG) packages, which in practice are repacked game dumps. shadPS4 removed its own installer. Recommend emukeep only *calls* a user-installed tool and never ships or downloads it. |
| RPCS3 `--installpkg` | GPL-2.0 (emulator) | Low for emukeep, which only invokes the emulator. `.rap` licences are per-user activation files. |
| Eden | GPL-3.0-or-later | The emulator itself is a DMCA target (Releases repo blocked since 2026-03-05, HTTP 451). Its source mirror is still up. emukeep should not download Eden. |

## 8. What this means for emukeep's import design
1. **The adapter shape:** a per-system "install target" resolved from the emulator's own config:
   - Eden `external_content_dirs`
   - RPCS3 `vfs.yml` `/dev_hdd0/`
   - shadPS4 `install_dirs`/`addon_install_dir`
   - Cemu `mlc_path` and game paths
   
   Plus a per-system ES-DE entry writer: serial file, symlink, `.wiiu` or plain file.
2. **Capability checks by emulator version.** Native `.nsz` in Eden and native encrypted ISO in RPCS3 depend on the build. emukeep's version table (#5, #13) should gate whether it decompresses or decrypts, or passes the file through as it is.
3. **RPCS3:** use `--headless --installpkg <staging dir>` and verify the result through the filesystem, because the exit code is always 0.
4. **PS4 and PS3 entries:** consider moving to ES-DE's stock serial files. That removes the symlinks and the custom launcher, which is less for emukeep to own.
5. **Wii U:** either keep MLC install plus a custom `.wiiu` system, or pack a `.wua` per game with ZArchive, which uses stock ES-DE. NUS folders can stay as they are instead of being rejected.
6. **External tools stay optional and user-installed.** emukeep detects them and gives a clear "install X" failure, as the reference does. It never downloads or bundles PS3Dec, ps4-pkg-tool or nsz.
