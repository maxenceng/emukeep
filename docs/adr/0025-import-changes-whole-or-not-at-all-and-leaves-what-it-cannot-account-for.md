# 25. import and merge-discs change each thing whole or not at all, and leave what they cannot account for

Status: accepted

## Context

`import` and `merge-discs` move a user's games, saves and game lists. A run can be stopped, killed or
fail halfway, and other tools write the same folders.
[ADR 7](0007-import-trashes-natively-and-leaves-what-it-does-not-handle.md) to
[ADR 10](0010-wiiu-import-installs-decrypted-folders-into-the-mlc.md) and
[ADR 6](0006-merge-discs-skips-what-it-does-not-know.md) decide what each one does; this records the
rules their code shares. Paths are relative to `crates/emukeep-core/src`. Saved from the code's
comments (#190).

## Decision

- **The library never holds half of a file or folder.** A move is a rename on one drive. Across
  drives the copy is written under a hidden `.emukeep-<name>.partial` beside the destination, renamed
  once whole, and only then is the source removed. Interruption is looked at between pieces of the
  copy. A partial copy a killed run left there is cleared before the next one. A link inside a
  folder is copied as a link (`import/place.rs` `move_file`, `move_folder`).
  These moves do not refuse a taken destination, so a caller picks a free name first.
- **A copied source is renamed out of the way before it is removed.** The copy is renamed into place
  first, then the source is renamed beside itself to `.emukeep-import-<name>`, which no run imports,
  then removed. A source that cannot be renamed fails the item and the copy is taken away. One that
  cannot be removed counts as moved, and the log names what is left. The same rule holds for the move
  to the failed folder. What these moves take out of the library, an undo or a withdrawn copy, is
  renamed to the partial name before it is removed. An undo writes its copy back as
  `.emukeep-import-<name>.partial`, which the next watch run clears. An item that holds nothing but
  such leftovers, as when the download was a
  folder inside it, was moved, so it goes to the Trash and not to the failed folder, with a warning, as
  its ES-DE entry may be missing (`import/place.rs` `remove_copied`, `move_back`; `import/pass/item.rs`
  `loose`). A copy to the failed folder is written under its final name: a kill there can leave half
  of one, with the download whole.
- **An importer journals every change outside the watch folder and undoes it last first.** A move
  is moved back the way it came, copied across drives where it was copied there
  (`import/undo.rs` `Journal`).
- **A merge is a list of steps that can each be undone, and no step overwrites.** A move, a new file
  or a backup onto a taken path is refused. A rewrite or a delete carries the bytes read when the run
  planned it and is refused when the file no longer holds them. Undo writes those bytes back, never
  something decoded and written again (`import/steps.rs` `Step`, `run`).
- **A repair undoes only what is surely a merge.** A `Game.m3u/` with no playlist is not split. One
  whose folder holds files the playlist does not list keeps them and the folder. Media `Game.<ext>`
  is left when a file with the stem `Game` is beside the folder, as the media is that game's
  (`import/repair.rs` `split`, `media`). A sheet that names a path instead of a file beside it is
  refused, as the move would leave the folder (`import/sheets.rs` `tracks`).
- **What cannot be read is never taken for absent.** A folder or entry that cannot be opened is the
  reason an item fails, because it may hold the game or the newer version: taking it for nothing
  would list a game twice or replace a newer title. A link that leads nowhere, or content that is
  read and names no game, is no entry (`import/switch/library.rs` `scan`, the `library.rs` of
  `import/ps3` and `import/ps4`, `import/wiiu/entry.rs` `holding`, `import/wiiu/installed.rs`, each
  importer's `contents`).
- **A check of an XCI's partitions that fails does not refuse the file.** The partition tree is read
  only to learn whether the compression is in blocks. When it cannot be read the file counts as
  solid, and `nsz` judges the rest (`import/switch/container.rs` `xci`).
- **The pass moves nothing it did not hand over.** A path an importer names as failed that is outside
  the item, a `..` included, is reported and left (`import/pass/item.rs` `apply`, `within`).
- **Only what is a copy is cleared after a killed run.** What is named `.emukeep-import-*` at the top
  of a watch folder is a scratch folder, a copied source or an unfinished copy back, all duplicates of
  what is kept elsewhere, and the next watch run removes it (`import/pass/archive.rs`
  `remove_stale_scratch`). A `.<name>.emukeep-new` staged update may be the only copy of a download,
  so no import deletes it: it is put in place, or sent to the Trash when what is installed is the same
  or newer, and left as it is when a version cannot be read (`import/swap`).
- **An interrupted update swap is finished before any item.** It runs once per system in each run,
  for a watched folder and for named paths, under the conditions that hold that system's items. A
  set-aside update is only taken for one when its title and version match its name. A title left with
  none installed gets the staged update or, failing that, the set-aside one; where neither can be put
  in place, or the set-aside one cannot be read, the log says why. Under a Cemu game path a folder's
  name does not tell its title, so a lone folder there that looks set aside is left without a word:
  it may be the user's own (`import/swap/find.rs`).
- **The run lock is unlocked, not only closed.** A child forked while the lock was held keeps a copy
  of the descriptor until it execs, and the `flock` lasts as long as any copy
  (`import/pass/lock.rs` `Lock`).
- **A file system's times are given a second of slack.** They are only kept to within a second or
  two, so RPCS3 is taken to have written a file dated up to one second before it started
  (`import/ps3/package.rs` `written_since`).
- **A game path of Cemu that is not there holds nothing, and is no error,** as Cemu reads nothing from it
  either (`import/wiiu/installed.rs` `holding`).
- **The files holding an id are named after their system** (`.ps3`, `.ps4`, `.wiiu`). Those are the only
  systems that write one, and a system whose file extension differs from its name would need a field of its
  own (`import/library.rs` `Library`).

## Consequences

An entry that is unreadable, even one that has nothing to do with the incoming game, fails items
until the user fixes it. What an interruption cannot put back is logged, and the next run sees it
on disk.
