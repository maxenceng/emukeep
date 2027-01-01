# 27. `apply` stages a target in memory, reads back what it saved and puts everything back when a write fails

Status: accepted

## Context

`apply` writes the user's real config files. One target can have several installs, which may share
files, and a run writes settings, per-game files, content files and whole folders. A half-written
target is worse than an untouched one, and some of the order and the checks below could be undone by
someone who does not know why they are there. Paths are relative to `emukeep-core`'s `src`, unless
another crate is named.

## Decision

- **A process list that cannot be read refuses the target unless `--force`.** The target may run,
  and `apply` never writes a running target. `--force` is the user vouching that it does not run. A
  target known to run is refused with `--force` too. A target with no declared process is written,
  with a warning.
- **`apply` reads no `doctor` type.** The checks of a target are handed in as an `Admission`
  (`apply/target.rs`).
- **Everything is staged in memory before anything is written** (`apply/stage`). A refusal from an
  adapter or a codec stages nothing in part. A forced display profile the intent lacks, and a file
  that cannot be opened to compare, are refused before the first write.
- **Per game, a file is placed before any name is enabled, whatever order the intent lists them
  in**, since enabling sees only what was staged before it (`apply/games.rs`, `contents`). Global
  folders likewise come before global names (`apply/global.rs`). A change is reported only if the
  file it made it in still differs, as placing may change a file that enabling brings back.
- **Every install of a target is written**, each with the translations of its own version. Two
  installs that need different text in one file refuse the target, as the last save would undo the
  first. An install that leaves the file as it is needs the text on disk, so it conflicts with one
  that changes it (`apply/stage/mod.rs`, `shared_files`). The same text staged twice is saved once,
  and a shared folder is placed once, as a second placement would take the first for the user's own.
- **The matched display profile is written with the global entries**: its native entries, then what
  the adapter makes of its render target, aspect and docked flag, translated per version, copied
  into game files where the adapter copies global entries, and read back like any entry. A key a
  native entry also names is that entry's. A profile that did not match keeps its keys as the files
  hold them, and a request with no display writes no profile.
- **A saved config is written through a symlink. A placement and a content file replace the link.**
  So the file a link points at is never written by a placement, and a destination that is a symlink
  never counts as already holding the file (`apply/placements.rs`, `holds`).
- **The bytes of every file are taken before the first write** (`apply/save.rs`, `save`), so a file
  that cannot be read stops the target with nothing to put back, which is *refused* and not
  *failed*. A save is a rename, so the one that fails changed nothing. A copy is not atomic, so a
  failed placement is put back with the ones before it.
- **Global content is placed after every file is saved and read back, and folders last**, undone
  together when one fails. Placing needs no staging of its own: the adapter's destination query
  refuses what placing would refuse before anything is written, and a file already at its
  destination with the same bytes is left alone.
- **The read-back compares each key with what the file held in memory when it was staged**, so it
  needs no second idea of what a value reads as. What the emulator drops when it loads the file is
  `check-update`'s probe. A mismatch is reported as a file changed under emukeep or a codec that did
  not keep the value, never as the emulator rejecting it. A file a layout wrote has no key list, so
  its whole text is compared.
- **`apply::writes` stages exactly as a dry run does**, so `update` backs up what the real `apply`
  will write (`apply/writes.rs`). A target that still needs a first run is an error there, as nothing
  can be staged in a config that is not there.
- **`pads --fix` and `prune --apply` follow the same rule.** All files of a target are staged or
  backed up and read before the first change, and a failure puts all of them back
  (`emukeep` `pads/fix.rs`, `apply/prune/save.rs`). `pads --fix` refuses two installs that would
  write different bytes to one file, and its read-back ignores files it did not write. A deletion
  by `prune` removes a link itself, so the link is kept to be made again.

## Consequences

- A named target that the intent does not hold is refused as a target, and the others still run.
- A target left out of a run of everything for having no install is *skipped*. Named on the command
  line it is *refused*.
- A target that is refused after its first run keeps the config that run made, and reports it.
- Folders a save created stay after a failure.
- The originals are held in memory only. A killed `apply` is not put back.
