# 20. The adapters replace whole what the intent owns, and leave what they cannot tell is theirs

Status: accepted

## Context

The adapters share how they place content files and folders, rewrite the pad ids in a config and
unplug a player whose pad is gone. Each of these changes a user's files. Merging into them, writing
through a link or guessing at a line looks harmless and loses something.
[ADR 11](0011-prune-judges-through-the-emulators-layers.md) sets the same caution for `prune`.

## Decision

- **A placed content file replaces the one the emulator has for the game.** A file corrected in
  `files/` then reaches the emulator. Merging by name would keep the old patch, and a second file
  beside it would be applied too. Two different files for one destination in a run are refused, as
  only one could be kept (`content::place`).
- **A placed folder is the whole folder.** Merging mods or textures would keep stale files loaded.
- **A placement never writes through a link.** It copies beside the destination and renames over it,
  so the file or folder is whole or not there, and a link is replaced, not followed. An edit of a
  file the user already has does write through a link, as does a rewritten binding
  (`TextFile::new` against `TextFile::edited`).
- **A replaced folder is kept until the run is done,** so a failed run puts it back. The scratch
  folder is on the same filesystem, where the emulator reads no dot-folder as content (Eden's `load`
  reads only title-id folders). What a crashed run left under emukeep's scratch names is deleted.
- **What a run stages counts as on disk.** A staged file stands for the one at its path, so a patch
  placed in a run can be enabled in it.
- **A name is looked for as a patch before a cheat.** In DuckStation, shipped patches that cannot be
  read stop the search, so a patch is never enabled as a cheat. PCSX2 goes on to the user's cheats
  and names the unreadable archive only when the name is nowhere. What an install ships is read only
  when the game's own files do not settle it, and once, as reading it may run an AppImage's runtime.
- **When placing content, an unreadable config is an error, never the default.** Taking the default folder would put a
  game's files where the emulator does not look.
- **Pad ids are rewritten as bytes, and only the id's bytes change.** A config may not be UTF-8. A
  binding that cannot be read is listed with the reason and the rest of the file is read on. A file
  that cannot be read is reported, not taken for "no binding". A rewrite is refused whole when a
  file changed since it was read. A position (`SDL-<n>` in PCSX2 and DuckStation) is listed and
  never rewritten, as it names no pad.
- **The controllers context judges bindings.** The CLI passes bindings there as values and the chosen
  ids back, so no adapter names a `controllers` type.
- **Only a player set to a pad is unplugged.** In PCSX2 and DuckStation a section counts when the
  keys its controller reads, and the macros, bind `SDL-` inputs and no other device. Choosing a light
  gun or a mouse in the emulator keeps the pad's old lines, which the new controller does not read.
  For a controller type whose keys emukeep does not know, every key counts. An absent player who
  cannot be judged gets a warning and does not stop the others.
- **The file a placement replaces is only compared with the new one,** so one that is not UTF-8 is still
  replaced and not refused (`adapters/content/place.rs` `stage_text_in`).
- **The cache of what an install ships is used even after a panic left its lock poisoned,** as each entry is
  added only once it has been read whole (`adapters/content/shipped.rs` `cached`).
- **A Dolphin player who cannot be plugged in gets a warning, and the bindings are still written,** as they
  are of use without it: the person can plug the player in in Dolphin (`adapters/dolphin/layout.rs`).
- **When the file that says whether a player is plugged in cannot be read, its bindings are judged as
  plugged in** (`adapters/dolphin/bindings.rs`).
- **When the PCSX2 or DuckStation config cannot be read, no input profile is listed,** as where they are is
  not known (`installs.rs` of both).

## Consequences

A patch, cheat file or folder edited by hand where emukeep places one is overwritten by the next
`apply`. A binding holding a `/` that is not an `SDL-` input, a path among them, keeps its player
plugged in.
