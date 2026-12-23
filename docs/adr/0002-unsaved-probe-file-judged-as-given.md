# 2. A file the probed build did not save is judged as given, and named

Status: accepted

## Context

`check-update` gives the build a scratch copy of every file the intent writes, and counts a write to
any of them as the build saving. A build saves only what it loaded, and that is often not every
file:

- RetroArch run with no core (null drivers, `--max-frames`) never writes a core's options file
  (`.opt`) or override (`<Core>.cfg`).
- Cemu does not rewrite its controller profiles.
- No emulator rewrites a game's own settings file unless that game runs.

An entry in a file the build left alone reads back exactly as it was staged. It comes out kept,
renamed or meaning-changed through the candidate's tables, but never dropped or reset, because the
build never had the chance to drop or reset it.

## Decision

Such a file does not make the probe inconclusive. Its entries are judged as it was given, and the
report adds a note naming the file (and its game) as not saved by the build.

A copy counts as unsaved when its bytes, modification time, inode and size are all unchanged since
the probe wrote it. A copy that cannot be read is never called unsaved: reading it back reports why.

## Consequences

- A RetroArch probe with core-option entries, or any probe with per-game entries, can still come
  out intact. The reader sees which of its entries the build never touched.
- Making an unsaved file inconclusive would make those probes inconclusive every time, so a timer
  would retry them forever. Reverse this only together with a way for the build to load those
  files (a core or a game run under the probe).
- When a build that writes only when it migrates wrote nothing, its one note already says every
  entry is judged as given, so no file is named on top of it.
