# EmuDeck and ES-DE: settings and folders

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.

A fact here was not checked again against upstream unless it says so. Paths in `code` are relative
to `crates/emukeep-core/src/`.

## EmuDeck

- The app keeps `settings.json` in `~/.config/EmuDeck`. The file is there once the app has run, and
  its `version` key is the app's version.
- The app rewrites `settings.json` while it runs and on exit. Its process is `emudeck` or `EmuDeck`
  inside the AppImage, or `EmuDeck.AppImage`.
- For a key `settings.json` does not hold, `jq` writes the word `null` into `settings.sh`. So
  emukeep writes `null` to the copy of a key the intent unsets (`adapters/emudeck/mirror.rs`).
- A `settings.sh` that is not there sets nothing, as the launchers source nothing from it.
- `emulationPath` of `settings.sh` is the folder of ROMs, BIOS and downloaded media (`roms`,
  `tools/downloaded_media`).
- EmuDeck leaves keyboard bindings beside the pad's in PCSX2's `[Pad1]`.
- The AutoMap toggles and the launcher rules are in
  [the AutoMap research](4-emudeck-automap.md).

## ES-DE

(`adapters/esde/library.rs`, `adapters/esde/systems.rs`)

- ES-DE's folder is `~/ES-DE`. Its processes are `es-de`, `ES-DE` and `ES-DE.AppImage`.
- `settings/es_settings.xml` holds `ROMDirectory` and `MediaDirectory`. When one is not set, emukeep
  takes EmuDeck's `roms` or `tools/downloaded_media`, and without EmuDeck ES-DE's defaults
  `~/ROMs` or `~/ES-DE/downloaded_media`.
- A system's list is `gamelists/<system>/gamelist.xml` of ES-DE's folder, or `gamelist.xml` in the
  system's ROM folder when `LegacyGamelistFileLocation` is true.
- `custom_systems/es_systems.xml` adds systems. One with the name of a shipped system replaces it
  whole.
- The compiled-in `adapters/esde/shipped/es_systems.xml` is the Linux file of the ES-DE 3.5.0
  AppImage, without its one comment (a title line).
- A command starts an emulator as `%EMULATOR_<NAME>%`, RetroArch's core as the file after `-L`.
- Whether an emulator reads `.m3u` is a compiled-in table from each emulator's source
  (`adapters/esde/emulator.rs`, `CORES`), explained in [the multi-disc research](53-multi-disc.md).
- ES-DE lists a game that is in a subfolder of a system's ROM folder, so `import` looks for Switch games
  there at any depth (`import/switch/library.rs`, `scan`).
