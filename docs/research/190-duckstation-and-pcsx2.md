# DuckStation and PCSX2: files, formats and versions

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.

A fact here was not checked again against upstream unless it says so. Paths in `code` are relative
to `crates/emukeep-core/src/`.

## DuckStation: version of a build

- `gen_scmversion.sh` writes two strings into `scmversion.cpp`: `g_scm_tag_str`, which is
  `git describe --dirty` (`0.1-13119-g77844bb79`, or `v0.1-12640` on a release tag), and
  `g_scm_version_str`, the same without the hash.
- A compiler lays a string literal out between two NULs. So a version is a whole NUL-delimited
  string that is such a tag. Text that only holds one, such as a library's `libfoo-0.1-2`, is not.
- The longest build text is a `v`, `0.1`, a dash, a count and a describe's hash: 48 bytes is room
  enough. Two different builds in one binary give no version (`adapters/duckstation/binary.rs`,
  `version_of`).
- In an AppImage the binary is `usr/bin/duckstation-qt`.

## DuckStation: folders and shipped files

- Data root: `$XDG_CONFIG_HOME/duckstation` when that is absolute, else `~/.local/share/duckstation`
  (`Core::SetDataRoot`). The Flatpak has its own under `~/.var/app`.
- Portable mode, a `portable.txt` or a `settings.ini` beside the AppImage, is not followed.
- `settings.ini [Folders]` moves the per-game folders. An empty value means the default. A relative
  path is under the data root (`LoadPathFromSettings`).
- `resources` is looked for in the folder of the binary, where a link to it leads
  (`Core::SetAppRootAndResources`). The Flatpak unpacks the AppImage into `/app/squashfs-root`.
- Shipped in `resources`: `patches.zip` and `cheats.zip` (one `<SERIAL>.cht` each) and
  `discsets.yaml`.
- A tool that does not look at `XDG_CONFIG_HOME` may write to the other data root, so emukeep knows both
  (`adapters/duckstation/installs.rs`, `other_root`).
- emukeep's zip reader does not check an entry's CRC (`adapters/zip`).

## DuckStation: INI files

Read by `INISettingsInterface::LoadFromString`, with no SimpleIni since build 10920
(`adapters/duckstation/ini.rs`).

- A line is trimmed. A line starting with `#` or `;` is a comment.
- `key = value` is split at the first `=`. A key may be on several lines, read in order.
- Section and key names are compared with their case since build 10939.
- A value ends at `#` or `;` unless the whole value is in double quotes, which are not part of it
  (`StripValueComment`). `SaveSection` quotes such values.
- A line that opens a section and never closes it is skipped, so the lines after it stay in the
  section before.
- True booleans (`StringUtil::FromChars<bool>`), any case: `true`, `yes`, `on`, `1`, `enabled`.
- When a key is on several lines, DuckStation reads the first one for a single value
  (`adapters/duckstation/ini.rs`, `first`).

## DuckStation: `.cht` files, patches and cheats

Read by `Cheats::ParseFile` and `FindChtFilesOnDisk` (`adapters/duckstation/cht.rs`).

- A code is a `[Name]` line, `Key = value` settings and the code lines.
- A code with no code lines is dropped, as is one with `Ignore = true`.
- `Enable` does not turn on a code with `Activation = Manual`. An activation name DuckStation does
  not know leaves the activation as it was.
- A later code of the same name replaces the earlier one. A group name read before a code is used
  up by that code.
- A comment starts at the first `#` or `;` that no backslash escapes (`StripComment`).
- DuckStation drops a code whose lines it cannot parse, and an `Enable` for it then does nothing.
  emukeep does not check the code lines.
- A game's files are `<serial>*.cht` (`GetChtTemplate`). The match is case sensitive on Linux. A file
  with the game's hash in its name is read only for the disc with that hash. emukeep does not know
  the hash, so it counts every such file.
- `Enable` is read from `[Patches]` and `[Cheats]` of the game's settings. Cheats run only with
  `[Cheats] EnableCheats = true`.
- The cheats DuckStation ships are read unless `[Cheats] LoadCheatsFromDatabase` is false. The
  game's settings win over `settings.ini` (`adapters/duckstation/content.rs`).
- Patches and cheats are looked up by the serial of the disc that runs, so a `.cht` for a later disc
  of a set works under that disc's serial.

## DuckStation: disc sets

- `resources/discsets.yaml` first ships in build 9572 (August 2025). Before it the sets were in the
  game database, which emukeep does not read.
- It is a list of sets, each a `name` and a `serials` list in disc order
  (`GameDatabase::ParseYamlDiscSetEntry`). emukeep reads only that shape: block items or a `[A, B]`
  list, quoted or not, with or without a trailing comment (`adapters/duckstation/discsets.rs`).
- DuckStation drops from a set a serial that is empty, listed twice, already in an earlier set, or
  absent from the game database. emukeep cannot know the last one, so a first disc that the database
  lacks is still taken as the first.
- A first disc's settings file that is absent or unreadable does not ask for separate disc files.

## DuckStation: ids, pads, probe

- Besides a serial, DuckStation names a game with no serial `HASH-<hash>` or `LSP-<hash>`. emukeep
  accepts neither.
- Pad binding names are `s_binding_info` of `digital_controller.cpp` and `analog_controller.cpp`.
  The analog LED is a light, not a binding.
- There are `NUM_CONTROLLER_AND_CARD_PORTS` pad sections: two ports, each with a multitap of four.
- With no `settings.ini` DuckStation writes its defaults, pad bindings included. With one it does
  not fill them in, so a first run seeds nothing. The seeds and what was observed are in
  [the headless probing research](20-headless-probing-steamos.md).
- Process names: `duckstation-qt` for a native install. An AppImage's command name is `AppRun`.
- Every SDL binding needs the SDL input source on: `SDL` and `SDLControllerEnhancedMode` in
  `[InputSources]`. The layouts of both emulators turn them on.
- `Type = None` in `[Pad2]` is the default of both DuckStation and PCSX2 for player 2. A game sees the
  controller of a `Type` whether its pad is there or not.

## PCSX2: folders and shipped patches

- Data root: `$XDG_CONFIG_HOME/PCSX2` when that is absolute, else `~/.config/PCSX2`
  (`EmuFolders::SetDataDirectory`). `PCSX2.ini` is in its `inis` folder. The Flatpak has its own
  under `~/.var/app`.
- Portable mode and an AppImage's own `.config` folder are not followed.
- `PCSX2.ini [Folders]` moves the per-game folders. A relative path is under the data root. Read
  these values as text: a folder called `2024.10` would otherwise be taken for a number.
- `patches.zip` is at `usr/bin/resources/` in an AppImage, at `bin/resources` in a Flatpak, and under
  `share/PCSX2` (`PCSX2_APP_DATADIR`) in a distribution's package.
- An empty value in `[Folders]` means the default folder, as a missing key or file does
  (`adapters/pcsx2/installs.rs`, `folders`).

## PCSX2: INI files

PCSX2 reads them with SimpleIni: section and key names ignore case, sections that differ only in
case are merged, and every line of a repeated key is kept. emukeep's INI codec takes names as
written, so an edit first looks up the file's spelling (`adapters/pcsx2/ini.rs`, `place_of`).

## PCSX2: `.pnach` files, patches and cheats

Read in `pcsx2/Patch.cpp`, the same from v2.0.0 to v2.9.226 (`adapters/pcsx2/pnach.rs`).

- A patch is a `[Name]` line and the lines under it. Lines before the first name are unnamed patches:
  always applied, and not enabled or disabled by name.
- A `//` comment starts anywhere in a line, inside a name too (`TrimPatchLine`). The text left
  before a trailing comment is not trimmed again, so `[Name] // note` is not a name and
  `[Name]// note` is.
- A game's files are `<serial>_<crc>*.pnach` and `<crc>*.pnach` (`GetPnachTemplate`,
  `FindPatchFilesOnDisk`). The match ignores case.
- When any file of the game has a `patch=` line before the first name
  (`PatchStringHasUnlabelledPatch`), PCSX2 does not use the patches it ships for the game.
- In the shipped zip PCSX2 looks for the entry with serial and CRC, else the one with the CRC alone.
- `Enable` is read from `[Patches]` and `[Cheats]`. Then `[Patches] Disable` is taken out of the
  patches, so a name in both stays off. emukeep removes the `Disable` line when it enables a patch.
- `[Cheats]` is ignored unless `[EmuCore] EnableCheats` is true.
- PCSX2 leaves its shipped patches out when a file of the game has an unnamed patch, to avoid applying a fix
  twice.

## PCSX2: ids, pads, display

- A game is `<SERIAL>_<CRC>`, the CRC written `{:08X}`. Serials look like `SLUS-21269`,
  `SLPS-25045P` or `DMP-P205`. PCSX2 also reads `<CRC>.ini` for a game with no serial, which
  emukeep does not accept.
- Pad binding names are `s_bindings` of `PadDualshock2.cpp`. Two ports, each with a multitap of four.
- `upscale_multiplier` counts from 360 lines, the step the drop-down names its sizes by
  (`3x Native (~1080px/FHD)`, `4x` 1440p, `6x` 2160p). DuckStation's `ResolutionScale` counts
  from 240.

## PCSX2: first run and probe

- PCSX2 writes its defaults only when there is no `PCSX2.ini`. Given one with only a few keys it
  saves those and little else, and without `SettingsVersion` the next start waits in a message box.
  So a first run starts it with no config, and it writes at its start.
- Given a config whose `[UI] SettingsVersion` is not PCSX2's
  (`VMManager::Internal::CheckSettingsVersion`), it starts from defaults. Given a good config, it
  writes at its start only to migrate it.
- The setup wizard waits while `SetupWizardIncomplete` is true. The seeds and what was observed on
  v2.9.219 are in [the write timing research](3-config-write-timing-and-graceful-close.md).
- Process names: `pcsx2-qt` for a native install. An AppImage's command name is `AppRun`.

## Settings layers, as `prune` reads them

[ADR 11](../adr/0011-prune-judges-through-the-emulators-layers.md) and [prune](../prune.md) hold the
rules. The functions they were read from:

- DuckStation: `System::UpdateGameSettingsLayer`, `System::GetControllerSettingsLayer`, and
  `GameDatabase::Entry::ApplySettings` (applied after reading, so no layer).
- PCSX2: `LayeredSettingsInterface`, `VMManager::UpdateGameSettingsLayer`,
  `VMManager::LoadInputBindings`, and `VMManager::ApplyGameFixes` for `GameIndex.yaml` (no layer).
- PCSX2 ignores an input profile that is not there: the game then reads its own bindings and those
  of `PCSX2.ini`.
