# import

`emukeep import` takes games you downloaded into a watch folder and puts them in the emulation
library, then runs [merge-discs](merge-discs.md). It replaces `emu_import.py` and its systemd units.

```
emukeep import                      # a pass over every watch folder
emukeep import Game.nsp Pack.zip    # these now, without waiting for them to settle
emukeep import --system ps3 ~/x.pkg # a path that is in no watch folder
emukeep import --install-watch      # run it when a watch folder changes
```

Each system has its own importer, and only `switch` has one so far (see [Switch](#switch)): a system
with no importer is listed as not supported yet and its watch folder is left completely untouched.
Nothing in it is extracted, moved to the failed folder or trashed. `emukeep doctor` lists the same.

## Watch folders

`[import.watch]` in `emukeep.toml` maps a system (`switch`, `ps3`, `ps4`, `wiiu`) to a folder, an
absolute path or one under `~/`:

```toml
[import.watch]
switch = "~/Downloads/switch"
wiiu = "/mnt/games/incoming/wiiu"
```

With no `[import.watch]` the defaults are `~/Downloads/switch`, `ps3`, `ps4` and `wiiu`. A table
that lists some systems watches only those. An unknown system, a folder that is not a string and a
folder that is not absolute are refused when the intent loads, with their place in the file.

## Waiting for downloads

An item (a file or a folder) is touched only once it is **settled**: nothing in it changed for more
than 20 seconds and it holds no partial download (`.part`, `.crdownload`, `.tmp`, `.download`,
`.!qb`, `.aria2`, `.opdownload`), and no sibling of its own name carries one of those suffixes
(`<name>.aria2`, or the `<name>.part` a browser writes beside the empty file it makes first). Hidden entries (names starting with
`.`) are ignored. While an item was changed in the last 10 minutes, the run passes again every 15
seconds; it stops when none is, or after 6 hours, and the next run goes on. Paths named on the
command line skip the wait, but a partial download is refused.

## Archives

`.zip`, `.7z` and `.rar` archives, multi-part included (`.part1.rar` with `.part2.rar`, `.rar`
with `.r00`, `.7z.001`, `.zip.001`, `.001`), are extracted with your `7z` into a hidden scratch
folder in the watch folder, so it is on the same filesystem. Extraction waits until every part is
settled, a later part still under a partial suffix (`Game.7z.002.crdownload`) included, and a
later part is never opened on its own. Only parts of the same kind make a set: `Game.rar` takes
`Game.r00`, never `Game.zip.002`, and a bare `Game.002` belongs to `Game.001`, not `Game.7z.001`.

- `7z` fails (a truncated archive exits 2 with "Unexpected end of archive"): the archive and every
  part go to the failed folder, with `7z`'s last line as the reason.
- The importer finds nothing usable: the same, with "archive contained no recognised game files".
- `7z` is not installed: the archive fails naming `7z`; loose files still import. emukeep only
  looks for `7z` on `PATH`; it never installs or fetches it.
- Success: the archive and all its parts go to the Trash, and the log notes the extra files the
  importer ignored.

## What becomes of an item

- **Imported:** the source goes to the Trash.
- **Already in the library:** logged as skipped, and the source goes to the Trash.
- **Not recognised, or everything in it failed:** the whole item (an archive with all its volumes)
  goes to `~/Downloads/emu-import-failed/<system>/`, with ` (2)`, ` (3)` added when the name is
  taken, since that is what a retry starts from. Each reason goes to the log and the notification.
- **Some of it imported, some failed:** the failed files go to the failed folder, and the rest of
  the item goes to the Trash.

The Trash is the freedesktop one, written by emukeep itself: `files/` and `info/<name>.trashinfo`
in the home trash for a file on its filesystem, `$topdir/.Trash-$uid` for a file on another mount.
When neither can be written the file stays where it is and the run warns; the run does not go
back to it until the next run. Nothing is deleted.

## Every run

- A lock under `$XDG_STATE_HOME/emukeep/` keeps two runs apart. A second run exits 0 and says
  another import is running.
- Every detail goes to `$XDG_STATE_HOME/emukeep/import.log` with the time (UTC).
- One desktop notification sums the run up ("Game import: N done, M failed", each item, and
  "Restart ES-DE (or Rescan its library) to see new games"). Nothing is sent when nothing happened.
  Without `notify-send` the log says so and the run still imports.
- `merge-discs` runs after the run, when ES-DE is installed. If it refuses (ES-DE is running) that
  is logged and the import does not fail.
- Ctrl-C or SIGTERM (a stopped service) leaves each item either fully imported or in its watch
  folder, and removes the scratch folder.
- An item that fails still exits 0, as it is reported and recoverable from the failed folder. A
  refusal (a doctor check missing, a path in no watch folder, a system with no importer, old units)
  exits 1.

## --install-watch

Writes `emukeep-import.path` (a `PathChanged=` on each watch folder), `emukeep-import.service` (a
oneshot running `emukeep import`) and `emukeep-import.timer` (`OnBootSec=2min`,
`OnUnitInactiveSec=15min`, the fallback) into `~/.config/systemd/user/`, makes the watch folders,
reloads systemd and enables the path and the timer. Each unit starts with a line saying emukeep
wrote it; a unit of the same name without it is never replaced.

It refuses while emuscripts' `emu-import.path` or `emu-import.timer` are enabled, and names the
command that turns them off:

```
systemctl --user disable --now emu-import.path emu-import.timer
```

emukeep never touches a unit it did not write.

## Switch

`.nsp`, `.xci`, `.nsz` and `.xcz` files, loose or from an archive, are told apart by their title id:
the first run of exactly 16 hex digits starting `01` in the name, bracketed (`[0100…800]`) or not
(`Game 0100…800 v131072.xci`), the same as `launch` reads it, else the `.tik` name inside the NSP.
A last three digits of `000` is a base game, `800` an update, anything else DLC; a file with no
readable title id is a base game.

- A base game goes to ES-DE's `switch` folder. An update or DLC goes to the first
  `Paths\external_content_dirs\N\path` of Eden's `qt-config.ini` (`[UI]`), for the Eden install
  emukeep detects. emukeep reads that file and never writes it. With no external content folder
  every update and DLC fails with the reason (add one in Eden's Settings, General, External
  Content); base games still import.
- A truncated or invalid NSP (no `PFS0`, data past the end of the file, no `.nca` or `.ncz` in it)
  or XCI (no `HEAD` magic, valid size past the end) fails with that reason and goes to the failed
  folder.
- An update or DLC `.nsz` or `.xcz` stays compressed when the installed Eden reads them (from
  `0.2.2-rc0`; an Eden whose version cannot be read counts as not reading them). A base one stays
  compressed only when ES-DE's `switch` system (`custom_systems` over the shipped list) also lists
  the extension. A solid NCZ (not block-compressed) is always decompressed. Otherwise
  `nsz -D -o <scratch> --keys <Eden's keys folder> <file>` runs and the `.nsp` or `.xci` it makes is
  imported in its place. A missing `nsz`, a failing one or one that makes no `.nsp` or `.xci` fails
  the file, naming the tool; nothing half-written stays in the library.
- Only the newest update of a game is kept. A newer update replaces the one in the external content
  folder, which goes to the Trash; an older or equal one is already in the library. An update with
  no `[vNNN]` in its name, or beside an installed one with none, keeps both and warns in the log and
  the notification.
- A base game whose title id is in the ROM folder, or a DLC of the same title id and version in the
  external content folder, is already in the library. A base game with no title id is when a file of
  the same name and size is there; a different file of that name is placed with ` (2)` added.

```toml
[import.switch]
keep_old_updates = true     # keep every version of an update (default false)

[import.tools]
nsz = "/opt/nsz/nsz"        # absolute, or under ~/; default: nsz on PATH
```

An unknown key under either table, a `keep_old_updates` that is not true or false and a relative
`nsz` path are refused when the intent loads.

## Checks

`emukeep doctor` reports, for each watched system that has an importer, the watch folder (there and
writable, or makeable) and ES-DE's ROM folder (writable); a warning when `7z` or `notify-send` is
missing; and the systems with no importer yet. When `switch` is watched it also reports `nsz`
(ready, or a warning with the fix that says whether the installed Eden still needs it), Eden's
`keys/prod.keys` (a warning when absent) and Eden's external content folder (a warning when none is
set, it is not there or Eden is not found). That last check is a warning rather than missing
because it does not stop `import`: updates and DLC fail one by one, and base games and other
systems still go.
