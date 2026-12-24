# merge-discs

`emukeep merge-discs` puts the discs of each multi-disc game into one `Game.m3u/` folder, so
ES-DE shows one game and the emulator can swap discs. It replaces `m3u_merge.py`.

```
emukeep merge-discs --dry-run   # list everything, write nothing
emukeep merge-discs
emukeep merge-discs --force     # go on when the process list cannot be read
```

## Where it merges

Only on a system whose ES-DE extension list holds `.m3u` **and** whose active emulator reads
`.m3u`. The active emulator is the one ES-DE launches: the game list's `<alternativeEmulator>`,
else the system's default command from `custom_systems/es_systems.xml` over ES-DE's own list. A
game's own `<altemulator>` counts for its set. The others are skipped, with the reason printed:

- `3do` and `neogeocd`: ES-DE's list for them has no `.m3u`.
- PCSX2 and Flycast standalone, Yaba Sanshiro: the emulator does not read `.m3u`.
- An emulator emukeep has no knowledge of is never guessed.

DuckStation, Dolphin and the RetroArch cores known to read `.m3u` (Beetle PSX, SwanStation,
PCSX ReARMed, Beetle Saturn, Kronos, Genesis Plus GX, ...) merge.

## Which discs are a set

Names that match in every tag but the disc tag, numbered unbroken from 1 (or A), at least two.
Different subtitles per disc, a gap, or no first disc make an **uncertain set**: reported, never
merged. To merge one, list it in the intent, in play order:

```toml
[multidisc.groups.psx]
"Armored Core - Nexus" = ["Armored Core - Nexus (Japan) (Disc 1) (Evolution).chd", "Armored Core - Nexus (Japan) (Disc 2) (Revolution).chd"]
```

A listed file found nowhere is a warning. Archives (`.zip`, `.7z`) are never merged, listed or
not: a group that lists one is skipped, as is a group that lists a sheet's track rather than the
sheet. A `.cue` or `.gdi` moves with its track files and the playlist lists the sheet; a sheet
naming a track that is missing skips its set.

## What a merge does

- Moves the discs into `Game.m3u/` and writes `Game.m3u` there, one relative line per disc.
- In the game list, disc 1's `<game>` points at `./Game.m3u` with the disc tag taken out of
  `<name>`; the other discs' entries go. Every other byte stays, `<alternativeEmulator>` too.
- Renames disc 1's media in every media folder to `Game.m3u.<ext>`; other discs' media stay.
- A disc added later beside an existing `Game.m3u/` is moved in and the playlist rewritten.
- For RetroArch, its saves, states and per-content overrides `Game (Disc 1).*` become `Game.*`
  after a copy to `$XDG_STATE_HOME/emukeep/backups/merge-discs/<time>/`, in the folders
  `retroarch.cfg` names (sorting by core and by content folder, and saves kept beside the content,
  included; the discs themselves are never taken for saves). A `Game.*` that exists
  is never overwritten: it is skipped and reported. DuckStation's and Dolphin's saves are not
  touched.
- For a GameCube set with Dolphin, it warns when the intent does not set `AutoDiscChange` under
  `["Dolphin.ini".Core]`. It never writes the emulator's config.

## Repairs, on every run

- `Game.<ext>` media beside a `Game.m3u/` with no `Game.m3u.<ext>` is renamed. When both exist,
  neither is touched and the pair is reported.
- A `Game.m3u/` on a system whose list has no `.m3u` is split: the discs go back, the playlist
  and the empty folder are removed, and the game list entry and media go back to disc 1. It waits
  while the system's emulator runs, as a set does.

## Safety

It refuses while ES-DE runs, and when the process list cannot be read unless `--force` is given
(a program known to run is refused all the same). A set whose active emulator runs is skipped. A
failure in a set puts that set back from the bytes read before (files, game list, media, saves);
sets done earlier stay done. Ctrl-C does the same for the set in progress and starts no other.

The exit code is 1 for a refusal (ES-DE running, ES-DE or its ROM folder not found) or a set put
back; uncertain sets and skipped systems alone exit 0. `emukeep doctor` reports ES-DE, its ROM
and media folders and, per system, the emulator and whether it reads `.m3u`.

## What was seen, and what was read

ES-DE looks for the media of a folder named `Game.m3u` as `Game.m3u.<ext>`: seen on a real ES-DE
library, where merged games showed no cover under `Game.<ext>` and show it under
`Game.m3u.<ext>`.

RetroArch names the save of an `.m3u` after the playlist's base name (`Game.m3u` saves as
`Game.srm`). That is read from its source, not seen on a running install. It is relied on because
a wrong name loses nothing: each save is copied to the backups before it is renamed, and a
`Game.*` that exists is never overwritten.
