# 7. import trashes natively and leaves what it does not handle

Status: accepted

## Context

`import` consumes the files a user downloaded. emu_import.py trashed them with `gio trash`, which
needs GLib's tools (not on every Steam Deck) and says nothing about the mount a file is on. The
core of `import` also ships before any system's importer does, so a watch folder may belong to a
system nothing handles yet.

## Decision

- **The Trash is written by emukeep**, following the freedesktop Trash specification: `files/` and
  `info/<name>.trashinfo`, the name claimed by creating the trashinfo first. A file on the
  filesystem of the home trash goes there; otherwise to `$topdir/.Trash-$uid`, where the topdir is
  the highest folder above it on the same device. The shared `$topdir/.Trash` is not used. When
  neither can be written the file stays and the run warns: nothing is ever deleted outright.
  A name already in `files/` with no trashinfo (left by another tool) is taken too. A link is trashed
  as the link. The Trash folders are made readable by their owner only, as the specification asks.
- **`DeletionDate` is written in UTC.** The specification asks for local time, which needs a time
  zone database or a libc call (`unsafe`). A file manager may show the deletion time shifted by
  the offset; the file restores correctly.
- **A system with no importer is not touched at all:** no extraction, no failed folder, no
  trashing, no scratch folder. A path named on the command line in such a system is refused.
- **A unit emukeep writes carries a marker line, and one without it is never replaced.** That is how
  `--install-watch` and `update --install-timer` tell their own units from someone else's.
  `--install-watch` also refuses while emuscripts' `emu-import` units are enabled; retiring them is
  the user's.
- **Every unit name is checked before any unit is written,** so one unit that is not emukeep's leaves the
  others unwritten (`systemd.rs`, `write_units`).
- **An archive that fails is one failure,** with its later parts following it into the failed folder.

## Consequences

The Trash depends on no GLib tool, and its behaviour is tested against fixture filesystems. A
timestamp in the Trash is off by the UTC offset until a local time is available without `unsafe`.
Until an importer exists for a system, adding files to its watch folder does nothing.
