# 6. merge-discs merges only where it knows the emulator reads `.m3u`

Status: accepted

## Context

A `Game.m3u/` folder is useful only when ES-DE lists `.m3u` for the system and the emulator that
starts the game reads the playlist. A merge on a system where either is false hides the discs
behind a game that will not start. ES-DE lets a game list name another emulator per system
(`<alternativeEmulator>`) and per game (`<altemulator>`), and a command can be an
`emukeep launch <target>`, so which emulator reads the files is not the system's name.

## Decision

- **A compiled-in table says which emulators read `.m3u`** (`adapters::esde::emulator`):
  Dolphin and DuckStation, and RetroArch cores by name. PCSX2 and Flycast standalone and some
  cores are known not to; everything else is unknown. Unknown is skipped with the reason, never
  assumed to work. A new emulator is added when someone has checked it.
- **A label that matches no command of the system is skipped,** not read as the default command.
- **A game's `<altemulator>` overrides the system's active emulator for its set.**
- **Intent groups apply per system.** The same file name in two systems is two files.
- **Folders:** a missing ROM folder or an unwritable ROM or media folder stops the command (doctor
  `Missing`); a missing media folder only warns, as ES-DE makes it when it saves media.
- **Read-only toward emulator config:** the Dolphin disc-switch setting is warned about, never
  written, because the intent decides what is written to an emulator.
- **The folder is listed again after the repairs,** as they may have moved files, and the sets are looked
  for in what is there then (`import/system.rs`).
- **When saves and states are in one folder they are the same files,** so that folder is gone through once
  (`import/saves.rs`).

## Consequences

A system with an emulator outside the table is never merged until the table learns it. That is
the safe side of the error: a skipped system costs a line of output, a wrong merge costs a game.
