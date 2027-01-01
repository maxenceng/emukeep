# 11. prune removes only what the emulator's own layers prove redundant

Status: accepted

## Context

A per-game file looks redundant when a key equals the global value. That is wrong whenever the
emulator reads another layer between the two (a shipped per-game default, an input profile), or
reads the per-game file instead of the global one. Reading each emulator's source showed they differ:
Cemu reads its own game profile or the shipped one, never both, so a missing key is a built-in
value; Eden ignores the profile a game's `player_N_profile_name` names; RetroArch reads one `.opt`
or `.rmp`, not a stack; Ryubing loads a game's `Config.json` whole.

## Decision

- **Each adapter says what lies under a per-game file** (`Adapter::per_game_files`), and `apply`
  plans from those values and the intent's pinned keys. The adapter walks its emulator's layers and
  hands over the value each key reads without the file (or, for a file read whole, whether it
  equals the next one), not the layers themselves: the walk (Dolphin's revisions, Qt's
  `use_global`, RetroArch's first match, which sections skip a layer) is the emulator's rule. A
  fallback it cannot know (a built-in default it does not hold) keeps the key.
- **Sections an emulator reads from one file alone are kept.** DuckStation's controller sections
  (`[ControllerPorts]`, `[Pad<n>]`, `[InputSources]`, `[Hotkeys]`) come from the profile, the game's
  file or `settings.ini`, never layered, so a game's own controller key is read from nothing else;
  PCSX2's hotkeys leave the input profile out unless it sets `UseProfileHotkeyBindings`.
- **Values are compared as the emulator reads them,** so `1` and `1.0` are the same. A key repeated in a
  file is a list (a binding, a patch name) and is not judged line by line.
- **Cemu** judges a game profile against compiled-in built-in values, and keeps an emptied profile
  when Cemu ships one for the title or that cannot be told, as deleting it would make Cemu read the
  shipped one.
- **Eden's profile names are never listed or removed**, as they are labels in a game's own config.
- **Files read one at a time are judged whole** (RetroArch `.opt` and `.rmp`, Ryubing's `Config.json`),
  and a RetroArch file is kept when any other file of the core's folder could be read first, since a
  game's file and a content folder's are named alike.
- **`prune` is a dry run until `--apply`**, which backs each changed file up through `update`'s store
  under `backups/prune/<run>/` (not counted among `update`'s runs) before writing. A failed backup
  leaves the target unchanged. There is no undo command.
- **The `apply` context takes a `Backups` port**, which the CLI implements over `update`'s store, as
  contexts do not read each other.
- **A `retroarch.cfg` that is not there does not stop `prune`.** It stands for RetroArch's defaults, whose
  folders still hold what RetroArch wrote. One that cannot be read refuses the target
  (`adapters/retroarch/prune.rs`).
- **A shipped Dolphin game file is read even when it is not text,** as such a file names nothing a key could
  be read from (`adapters/dolphin/prune.rs`).

## Consequences

Less is listed than a comparison with the global config would list, and what is listed is safe to
remove. A new emulator version that adds a layer is a change to its adapter. A RetroArch user with
several per-game files in a core's folder sees fewer removals until the files agree.
