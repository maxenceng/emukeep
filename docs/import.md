# import

`emukeep import` takes games you downloaded into a watch folder and puts them in the emulation
library, then runs [merge-discs](merge-discs.md). It replaces `emu_import.py` and its systemd units.

```
emukeep import                      # a pass over every watch folder
emukeep import Game.nsp Pack.zip    # these now, without waiting for them to settle
emukeep import --system ps3 ~/x.pkg # a path that is in no watch folder
emukeep import --install-watch      # run it when a watch folder changes
```

Each system has its own importer, and the core ships none yet: a system with no importer is listed
as not supported yet and its watch folder is left completely untouched. Nothing in it is
extracted, moved to the failed folder or trashed. `emukeep doctor` lists the same.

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

## Checks

`emukeep doctor` reports, for each watched system that has an importer, the watch folder (there and
writable, or makeable) and ES-DE's ROM folder (writable); a warning when `7z` or `notify-send` is
missing; and the systems with no importer yet.
