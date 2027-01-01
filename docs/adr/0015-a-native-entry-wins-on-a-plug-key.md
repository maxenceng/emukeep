# 15. A native entry wins over a layout on a plug key

Status: accepted

## Context

#8 refuses an intent where a native entry and a semantic one, such as a layout, set the same key.
Since #145 a layout also says where its players are plugged in: Dolphin's `SIDevice<n>` and `Source`,
and `Type` of a PCSX2 or DuckStation pad. By that rule an intent with `SIDevice1 = 6` beside
`[layout.gamecube]`, which loaded before, would be refused whole, for every emulator. A GameCube
adapter or a real Wii Remote could no longer be set in the intent beside a layout, so a reset of
Dolphin's config would lose it.

## Decision

- **On a plug key the native entry wins,** and the intent loads. The user chose this at the review
  of #179. The layout neither plugs that player in nor unplugs them, with any number of pads, and the
  report names no such player. It still writes the player's bindings.
- **Only plug keys are excepted.** Every other key a layout writes is refused beside a native entry,
  as #8 says: two hand-written answers for one button have no winner a reader could guess.
- **The refusal is for global and profile entries.** A native entry of a game loads beside a layout on
  any key, and wins in that game's files, since per game beats global. #187 tracks where the layout
  of the same game still overwrites it.
- **The entry's value goes into a game's input profile too,** in PCSX2 and DuckStation. A game with a
  layout of its own reads `Type` there alone, so the entry would not hold for it otherwise.
- **Eden's `player_N_connected` stays refused as a global entry,** since it is not one of the keys
  that were excepted. As an entry of a game it always loaded beside a layout, and it wins there.

## Consequences

- An entry that plugs a player in, such as `SIDevice1 = 6`, keeps them plugged in for good, also with
  the pad gone, and a game may wait for it. `emukeep pads` then reports that pad as stale.
- The loader does not know of plug keys: an adapter leaves them out of the keys it says a layout
  writes, and reads the run's native entries (`Pins`) when it stages the layout.
