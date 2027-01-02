# 34. apply writes a game's Eden bindings into the game's file, and undoes a removed layout

Status: accepted

## Context

Eden reads a game's bindings from the game's own file, not from the profile the file names (#180).
It gives a player's keys no `use_global` line, and puts a missing one on the keyboard when the game
starts. A layout written only as a profile therefore gave the game keyboard controls. Bindings
written into the game's file stay there when the layout leaves the intent, so the game would not go
back to the general controls.

## Decision

- **The bindings go into the game's file and stay in the profile too.** This is what Eden does when
  a profile is chosen in its per-game window. Dropping the profile would leave a name that points at
  nothing.
- **`apply` undoes a removed layout, not `prune`.** The undo changes what the game does, and `prune`
  only removes what changes nothing ([ADR 11](0011-prune-judges-through-the-emulators-layers.md)). It
  is an exception to `apply` leaving keys the intent does not name alone, only for what carries
  emukeep's own name.
- **A player is recognised by the exact profile name** of that game and player. There is no record of
  what was written, and comparing bindings with the profile fails on files Eden filled with keyboard
  keys.
- **The player's lines are deleted, not only the name.** Both give the general controls back, but the
  other would leave old bindings in the file.
- **Whether a layout is gone is read from the intent, not from the run's plan.** With no pad, or a pad
  that gives no device, the plan has no bindings for a layout the user still wants.
- **`prune` skips every `player_N_*` key of an Eden game's file by name**, as older files, and a game's
  own native entry on such a key, carry a `use_global` line.
- **A layout writes every key of a player, `connected` too, unless the game's own entries set it.** A
  player switched off in Eden's window is switched on again when the pad is there, as in the general
  config.

## Consequences

- A binding changed by hand under emukeep's profile name is replaced while the layout is in the
  intent, and removed with it.
- `apply` keeps the profile and the game's file after the undo. Nothing deletes the profile; `prune`
  may still delete a game's file it empties.
- A native entry that sets only a player's profile name for a game leaves that player on Eden's
  keyboard keys, with or without a layout before it: Eden does not open the profile it names.
- The undo needs Eden to be a target of the intent.
- A player whose pad is gone is still judged from the profile file, as a game file written before
  this decision holds keyboard keys.
