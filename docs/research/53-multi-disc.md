# 53: How multi-disc games are handled per system and frontend

Ticket: maxenceng/emukeep#53. Researched 2026-12-09 against source code and first-party docs (commit hashes below). Reference implementation: the user's `~/.local/share/emucfg/m3u_merge.py` (read-only).

## Answer in short

- **ES-DE** shows a directory named `Game.m3u/` as one game when `.m3u` is in that system's extension list, and launches `Game.m3u/Game.m3u`. Neither ES-DE nor EmuDeck merges multi-disc games automatically. ES-DE only documents the layout and links a third-party script. EmuDeck has a manual zenity tool that writes playlists but leaves the game lists and media alone.
- The disc emulators EmuDeck uses read `.m3u`, except **PCSX2 standalone** (PS2), **Opera** (3DO), **NeoCD** (Neo Geo CD) and the **Yaba Sanshiro** core. Opera and NeoCD can't swap discs at all.
- The reference script has three defects:
  - It renames media to the wrong file name: ES-DE expects `Game.m3u.png`, not `Game.png`.
  - It lists `3do` and `neogeocd`, which ES-DE does not treat as `.m3u` systems.
  - Its disc-name regex keeps trailing tags in the group key, so Redump sets whose discs carry different subtitles never merge.
- Merging also renames the content, so per-content saves change: RetroArch saves are named after the `.m3u`. DuckStation and Dolphin don't depend on the file name.

## 1. ES-DE

### Directories interpreted as files
- User guide, "Multiple game files installation" and "Directories interpreted as files" ([USERGUIDE.md](https://gitlab.com/es-de/emulationstation-de/-/blob/master/USERGUIDE.md)): if a directory's name ends in a supported extension, ES-DE shows it as a file. On launch, "the file inside the directory that matches the directory name will be passed to the emulator". The PSX example is `~/ROMs/psx/Final Fantasy VII.m3u/Final Fantasy VII.m3u`.
- In code, `SystemData::populateFolder` turns any directory whose extension is in the system's `mSearchExtensions` into a `GAME` and strips the extension from the displayed `name` (`es-app/src/SystemData.cpp` ~L669-690). `FileData::launchGame` replaces the ROM path with the inner file whose name equals the directory name (`es-app/src/FileData.cpp` ~L1067-1080).
- **This only works where `.m3u` is in the system's `<extension>` list.** Linux `resources/systems/linux/es_systems.xml` @003f144:

| system | `.m3u` accepted | ES-DE default emulator | EmuDeck default (`configs/emulationstation/gamelists/<sys>/gamelist.xml`) |
|---|---|---|---|
| psx | yes | Beetle PSX | DuckStation (Standalone) |
| ps2 | yes (added in ES-DE 1.2.4) | PCEE2 (LRPS2) | PCSX2 (Standalone) |
| gc | yes (added in 1.2.1 "for the Dolphin emulator") | Dolphin core | Dolphin (Standalone) |
| dreamcast | yes | Flycast core | (ES-DE default) |
| saturn | yes | Beetle Saturn | Beetle Saturn |
| segacd / megacd | yes | Genesis Plus GX | (ES-DE default) |
| pcenginecd / tg-cd | yes | Beetle PCE | (ES-DE default) |
| **3do** | **no** (`.bin .chd .cue .iso .7z .zip`) | Opera | (ES-DE default) |
| **neogeocd** | **no** (`.chd .cue`) | NeoCD | (ES-DE default) |

On 3do and neogeocd, a `Game.m3u/` directory is listed as an ordinary folder that holds the separate discs. The `.m3u` inside cannot be launched.

### gamelist.xml
- A directory-as-file is a `<game>` whose `<path>` is the directory, for example `./Game (USA).m3u`. `GamelistFileParser::findOrCreateFile` matches the path component by component against the scanned tree (`es-app/src/GamelistFileParser.cpp` ~L35-125). The reference script's `<path>./{base}.m3u</path>` rewrite is correct.
- Entries whose path no longer exists are skipped with a "does not exist, skipping entry" warning (~L245-253), so leftover per-disc entries are harmless. The script deletes them anyway.
- ES-DE rewrites game lists when it exits (the reference script already skips while ES-DE is running). EmuDeck stores its `<alternativeEmulator>` choice in the same gamelist.xml (`functions/ToolScripts/emuDeckESDE.sh` ~L351-392), so edits must preserve that element.
- Scraper hash search "will not work for directories, scripts, shortcuts, .m3u files" (user guide, scraper section). A merged game is scraped by name.
- The metadata editor's Delete button is disabled for directories interpreted as files (user guide, "Delete").

### Media naming
- `FileData::getMediafilePath` builds `<media>/<system>/<type>/<subfolders>/<getDisplayName()>.<ext>` (`FileData.cpp` ~L338-357). `getDisplayName()` is `Utils::FileSystem::getStem(mPath)` (`FileData.h` L43), and `getStem` **does not strip the extension when the path is a directory** (`es-core/src/utils/FileSystemUtil.cpp` L613-630).
- The user guide states the same thing: "if the Directories interpreted as files functionality has been used … the 'file extension' added to the directory is also included in the game media filenames" (`dig.scummvm/` → `screenshots/dig.scummvm.png`).
- **The reference script has a bug here.** It renames disc 1's media to `base + suffix`, i.e. `Game (USA).png`, but ES-DE looks for `Game (USA).m3u.png`. The carried-over media is never displayed.

### Does ES-DE merge?
No. The user guide recommends making `.m3u` files and links an external "M3U files generator" Python script (Retroid Pocket wiki). There is no merge logic in the ES-DE source. As an alternative to merging, it suggests marking the separate disc files hidden.

## 2. EmuDeck
- `functions/ToolScripts/emuDeckM3U.sh` (@ef32537) `EmuDeckM3U <system>` is interactive (zenity). Nothing else in the EmuDeck repo calls it; presumably the EmuDeck app's tools menu does (not verified).
  - It matches only `(Disc N)`, case-sensitive with a single space.
  - It cuts the base name at ` (Disc N)` and drops every tag after it.
  - It moves discs into a plain `base/` folder (not `base.m3u/`, so ES-DE shows a folder) and writes `.m3u` files.
  - It does not update gamelist.xml or media, and its unquoted `mkdir -p $base_name` breaks on titles with spaces.
- So EmuDeck does **not** merge multi-disc games the way the reference script does.

## 3. Emulators: `.m3u` support and disc swapping

| System | Emulator | Reads `.m3u` | Swap mechanism | Source |
|---|---|---|---|---|
| PSX | DuckStation (standalone) | yes (`src/util/cd_image_m3u.cpp`) | Change Disc menu. README: "Merging of multi-disc games in game list/grid with memory cards shared between discs" and "Optional switching to the next disc when a supported game stops the CD-ROM motor" | README, `src/core/system.cpp` |
| PSX | Beetle PSX / HW | yes (`MEDNAFEN_CORE_EXTENSIONS "exe|cue|toc|ccd|m3u|pbp|chd|bin|img|iso"`, `libretro_options.h` L20) | RetroArch Disc Control | libretro docs `beetle_psx.md` |
| PSX | SwanStation | yes (`valid_extensions … m3u`, `libretro_host_interface.cpp` L122) | Disc Control | source |
| PSX | PCSX ReARMed | yes | Disc Control | `pcsx_rearmed.md` |
| PS2 | PCSX2 (standalone) | **no**: `VMManager::IsDiscFileName` accepts `.iso .bin .img .mdf .gz .cso .zso .chd` only (`pcsx2/VMManager.cpp` ~L2489) | manual System > Change Disc | source |
| PS2 | LRPS2 | listed in docs (`lrps2.md`: `.m3u`, Disk Control ✔) | Disc Control | docs only |
| GC | Dolphin (standalone) | yes, `.m3u`/`.m3u8` (`Core/Boot/Boot.cpp` ReadM3UFile, L64-105, L217) | when the game stops the drive motor and `[Core] AutoDiscChange` is True, Dolphin moves to the next playlist entry (`HW/DVD/DVDInterface.cpp` ~L1136-1141). **Default False** (`Config/MainSettings.cpp` L291) | source |
| DC | Flycast core | yes (`valid_extensions "chd|cdi|elf|cue|gdi|lst|bin|dat|zip|7z|m3u"`, `shell/libretro/libretro.cpp` ~L2300, L2566) | Disc Control | source |
| DC | Flycast standalone | **no** `.m3u` handling outside the libretro shell (grep of `core/` @d023ffa) | own menu | source |
| Saturn | Beetle Saturn | yes (`"cue|ccd|chd|toc|m3u|zip"`, `libretro.c` L60; disk control interface `disc.c` ~L504-548) | Disc Control. The doc's "Disk Control ✕" row contradicts the source and is stale | source |
| Saturn | Kronos | yes (`"cue|iso|mds|ccd|zip|chd|m3u"`, branch `kronos` `libretro.c` L847); docs omit it | Disc Control | source |
| Saturn | Yaba Sanshiro core | **no** (`"cue|iso|mds|ccd|chd"`, no disk control) | none | source |
| Sega CD | Genesis Plus GX | yes (`valid_extensions "m3u|mdx|…"`, `libretro/libretro.c` L3124; `disk_ctrl` L2880) | Disc Control | source |
| PCE CD | Beetle PCE FAST / Beetle PCE | yes (`"pce|cue|ccd|chd|toc|m3u"`) | Disc Control | source |
| 3DO | Opera | **no** (`valid_extensions = "iso|bin|chd|cue"`, `libretro.c` L235; no disk-control or eject code @973f5dd) | **no disc swap at all** | source |
| NeoCD | NeoCD core | **no** (`"cue|chd"`, `src/libretro.cpp` L89; no disk control) | none, but Redump has no multi-disc Neo Geo CD sets (below) | source |

RetroArch itself ([disc-swapping guide](https://docs.libretro.com/guides/disc-swapping/), [disc-images guide](https://docs.libretro.com/guides/disc-images/)):
- Disc Control > Disc Index cycles through the `.m3u` entries. Some games, for example Metal Gear Solid, need a visible "No Disc" step between discs.
- A content scan adds one playlist entry per `.m3u` and leaves out the discs it lists.
- Loading the `.m3u` "keeps one set of saves for the whole game".

## 4. Saves after merging (side effect)
- **RetroArch cores** name saves after the loaded content. Beetle PSX docs: loading `Final Fantasy VII (USA).m3u` gives `Final Fantasy VII (USA).srm` and `.1.mcr`; loading a `.cue` gives a save named after the `.cue`.
  - After a merge, saves made on the separate `… (Disc 1).srm` are no longer loaded.
  - Save states and per-content core-option overrides are also named after the content (general RetroArch behaviour, not re-verified for each core).
  - Beetle PSX HW docs: the texture-replacement folder name "has to match the .m3u filename".
- **DuckStation**, per-game-title cards (the default): for a disc set in its game DB it uses the disc set's save title, **but "prefer a disc-specific card if one already exists"**, governed by `[MemoryCards] UsePlaylistTitle`, default true (`system.cpp` ~L6590-6610, ~L6675-6695; `settings.cpp` L736). Separate discs played before the merge keep their own cards.
- **Dolphin / PCSX2** saves are keyed by game ID or memory card, not by file name. They are unaffected.

## 5. Disc-set naming (Redump)
- The No-Intro wiki naming page has no disc flag. The Redump wiki was unreachable (connection refused). So the conventions below come from the **Redump DATs mirrored in libretro-database** (`metadat/redump/*.dat`, PSX DAT version 2026.11.14).
- Form: `Title (Region) [(Languages)] (Disc N) [(disc subtitle)] [(Rev N)|(other flags)]`. The disc flag comes after region and languages; subtitles and revisions come after it.
- Letter discs `(Disc A)`/`(Disc B)` exist: PSX 2, Saturn 18, GC 10, 3DO 3, PCE CD 3. The reference regex `(Disc|Disk|CD)\s*\d+` misses them. PS2 has `(CD Version 3.6)`, which the regex correctly does not match.
- The reference script keys groups on `pre + post`, i.e. it **keeps the trailing tags**. Results of `python3 -I` with that same regex over the DATs:

| DAT | multi-disc titles (by prefix) | titles whose discs carry different trailing tags | groups that end up with one disc |
|---|---|---|---|
| PlayStation | 567 | 138 | 254 |
| PlayStation 2 | 74 | 30 | 89 |
| Saturn | 131 | 52 | 116 |
| Mega-CD/Sega CD | 21 | 9 | 25 |
| Dreamcast | 62 | 13 | 19 |
| GameCube | 72 | 3 | 4 |
| 3DO | 29 | 4 | 9 |
| PC Engine CD | 0 (letters only) | 0 | 0 |
| Neo Geo CD | 0 | 0 | 0 |

These counts are an upper bound: the DAT holds every revision and edition, and a user owns one. The structural cases are real, though:
  - per-disc subtitles: `Armored Core - Nexus (Japan, Asia) (Disc 1) (Evolution)` / `(Disc 2) (Revolution)`, `Metal Gear Solid 3 - Subsistence (Spain) (Disc 1) (Subsistence)/(Disc 2) (Persistence)/(Disc 3) (Existence)`, `Rival Schools (USA) (Disc 2) (Evolution Disc)`
  - tags on only some discs: `Voice Idol Maniacs (Japan) (Disc 1) (2M)` / `(Disc 2)`

A group key of "prefix up to the disc flag, plus tags that every disc shares" would merge these. Some subtitled discs are really separate games, e.g. the GC "2 Games in 1" compilations, so merging them is a choice.
- PS2 has 74 multi-disc titles but PCSX2 can't use a playlist, so merging PS2 discs is pointless with EmuDeck's default emulator. The reference script correctly leaves out `ps2`.

## Implications for emukeep
1. A merge feature should write `base.m3u/base.m3u` plus discs and **rename media to `base.m3u.<ext>`**, not `base.<ext>`. Rename gamelist `<path>` to `./base.m3u`, strip `(Disc 1)` from `<name>`, and keep `<alternativeEmulator>`.
2. Decide per system from the **active emulator**, not the system name. Gate on both:
   - the ES-DE system's extension list contains `.m3u` (read `es_systems.xml` and `custom_systems/`)
   - the emulator chosen in `<alternativeEmulator>` or the ES-DE default reads `.m3u`

   Drop `3do` and `neogeocd` from the reference set. For `dreamcast` with Flycast standalone, or `saturn` with Yaba Sanshiro, a merge breaks launching.
3. Rename per-content RetroArch saves, states and overrides from `… (Disc 1).*` to `base.*`, or at least warn. DuckStation and Dolphin don't need this.
4. Dolphin needs `[Core] AutoDiscChange = True` for hands-free disc 2. That is a candidate intent setting next to the merge.
5. EmuDeck's own M3U tool is not a substitute: plain folder, no gamelist or media handling, splits on spaces.

## Sources (commit / date read)
- ES-DE `gitlab.com/es-de/emulationstation-de` @003f144 (2026-12-07): `USERGUIDE.md`, `CHANGELOG.md`, `es-app/src/{SystemData,FileData,GamelistFileParser}.cpp`, `es-app/src/FileData.h`, `es-core/src/utils/FileSystemUtil.cpp`, `resources/systems/linux/es_systems.xml`
- EmuDeck `github.com/dragoonDorise/EmuDeck` @ef32537 (2026-12-09): `functions/ToolScripts/emuDeckM3U.sh`, `functions/ToolScripts/emuDeckESDE.sh`, `configs/emulationstation/gamelists/*/gamelist.xml`
- libretro docs `github.com/libretro/docs` @19ca00c: `guides/disc-swapping.md`, `guides/disc-images.md`, `library/{beetle_psx,beetle_psx_hw,beetle_saturn,kronos,yabasanshiro,lrps2,pcsx_rearmed}.md`
- Core sources (master, read 2026-12-09): libretro/beetle-psx-libretro @df773d8, beetle-saturn-libretro @673f3e5, beetle-pce-fast-libretro @2e08e70, beetle-pce-libretro @974fe08, opera-libretro @973f5dd, neocd_libretro @b1e04c7, swanstation @631f0fb, Genesis-Plus-GX `libretro/libretro.c`, yabause branches `yabasanshiro` and `kronos` `yabause/src/libretro/libretro.c`, flyinghead/flycast @d023ffa
- Standalone: stenzek/duckstation `README.md`, `src/core/{system,settings}.cpp`, `src/util/cd_image_m3u.cpp`; dolphin-emu/dolphin `Source/Core/Core/{Boot/Boot.cpp,HW/DVD/DVDInterface.cpp,Config/MainSettings.cpp}`; PCSX2/pcsx2 `pcsx2/{GameList,VMManager}.cpp`
- Redump DATs via libretro/libretro-database `metadat/redump/` (PSX DAT 2026.11.14); No-Intro wiki [Naming Convention](https://wiki.no-intro.org/index.php?title=Naming_Convention) (no disc flag documented)
