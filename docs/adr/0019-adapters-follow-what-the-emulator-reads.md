# 19. The RetroArch, Cemu, Ryubing and Eden adapters write what the emulator will read, and refuse or warn about what it would not

Status: accepted

## Context

Each of the four emulators has its own rules for which file and which value it reads. A write that
ignores them succeeds and changes nothing, or changes more than asked. The facts are in the research
on [RetroArch](../research/190-retroarch.md), [Cemu](../research/190-cemu.md) and
[Eden and Ryubing](../research/190-eden-and-ryubing.md).

## Decision

- **With several installs, `import` takes Cemu's or Eden's folders from the first that has a config,**
  in the order AppImage, Flatpak, native, so an install never run does not decide where games go.
- **A RetroArch file is judged by the configs as the run leaves them.** An entry in the same run that
  turns the switch on counts.
- **Every other RetroArch file that stands in the way of a core-wide entry is warned about, on every
  run.** An `.opt` or `.rmp` the intent does not name hides the whole core file. A `.cfg` hides only
  the keys it holds. emukeep writes only the files the intent names.
- **One RetroArch file named twice in a run is refused.** A game named like its folder or core has
  the same file, and the last save would drop the other's entries.
- **A RetroArch core is accepted from its folder or an info file,** since either can be there alone.
- **A RetroArch pad binding is listed and never rewritten,** as a position names no pad.
- **A RetroArch config that cannot be read is taken to use `sdl2`** (EmuDeck's driver), so `doctor`
  still checks it instead of going quiet.
- **RetroArch hotkeys need a button as the enable button.** The slot hotkeys move to the d-pad beside
  it, as EmuDeck has them. Another combo that does not start with it is left out with a warning.
- **A display profile takes the smallest size a RetroArch core offers that reaches the target,** else
  the largest with a warning. Flycast gets the `reicast_` name unless its file already holds a
  `flycast_` one.
- **A Cemu preset is chosen only when its name starts with the size and its `$width` and `$height`
  are that size,** so a heading preset is never picked.
- **A Cemu pack entry that is listed twice, or in the old `filename` form, is refused.** Which one to
  edit is the user's choice, and Cemu converts the old form when it is next closed.
- **A Cemu game profile starts from the shipped one, and is created only if an entry changes it.**
  Once the user's file exists Cemu no longer reads the shipped one.
- **A Cemu player is unplugged by emptying its profile only when it holds one SDL pad and at most a
  DSU server with no mappings.** In a game's file only emukeep's own profile name for that slot is
  removed.
- **A Ryubing pad item keeps its settings; a keyboard item or a new one gets a full set of defaults.**
  Ryubing needs them.
- **A Ryubing binding fix rewrites the id and leaves `backend`,** so `GamepadSDL3` is never written
  into a build that has none. A build of unknown or newer version takes the newest id form.
- **A Ryubing game is treated as having several files to open, not one.** With one, a game that only
  has content to place would get a new `Config.json` and lose the global settings.
- **An Eden player is unplugged in a game's file by removing `connected`, not by writing `false`.** A
  layout writes `connected` with the player's other keys, over a `false` set in Eden's window too; only
  the intent's own entry keeps its value ([ADR 34](0034-apply-undoes-a-games-eden-layout-taken-out-of-the-intent.md)).
- **An Eden player counts as a pad's when A and B are on a pad and no layout key is on another
  device.** A key on Eden's own keyboard default does not count: the layout leaves it there when the
  pad lacks the element, and Eden saves it as the user's value.
- **An Eden config that cannot be read is an error when placing mods,** not the default folder, and a
  run that moves `load_directory` places mods in the new one.
- **A whole stick bound to a button control is written as the stick's click** in PCSX2 and DuckStation
  (`LeftStick`, `RightStick`). A whole stick has no one binding, and its click is the nearest a button gets
  (`adapters/player_slot/sdl_ini.rs` `binding`).
- **A RetroArch game's own files are looked for among its staged files before the run's,** as they are not
  in the run until the game's content is staged (`adapters/retroarch/content.rs` `warn`).

## Consequences

- A folder's `.cfg` is not seen when judging whether RetroArch ignores a game's file, as the intent
  does not say which folder a game is in.
- A RetroArch path starting with `:` or otherwise relative is refused, as emukeep cannot tell where
  it leads.
- A Cemu preset's `condition` is not evaluated. The preset is written with a warning.
- A RetroArch AppImage with a `.AppImage.home` folder is given that folder's config, and the session's
  XDG variables are not applied to it.
