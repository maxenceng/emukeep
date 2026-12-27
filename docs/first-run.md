# First run

An emulator that is installed and was never run has no config yet, so there is nothing to write
your settings into. `apply` starts it once, headless, lets it write its own defaults, closes it
and then writes your intent over them.

## When

All three must hold:

- the emulator is installed;
- its main config is missing (for a generic target, a file your intent writes);
- your intent has something to write that needs a missing file: native entries, the matched display
  profile's, a layout or hotkeys, or content that is turned on for all games.

A target with a config is never started, and neither is one with nothing to write. A config that is
a link leading nowhere, such as one on a card that is not in, is not a missing config.

`emukeep apply --dry-run` starts nothing and says it would start the target once. What it
would then write is not listed, as there is no config to compare with yet.

## How

The start is the install's own, on your real home, with no redirect of its folders. A window goes
to a nested display of its own (`gamescope --backend headless`), so nothing appears on your
desktop. Ryubing needs no display. The emulator is closed the way `check-update` closes a probed
build, and the whole run is capped at 60 seconds.

Some emulators ask a question on their first start. emukeep writes the few keys that answer it
before the start and removes them afterwards; if your intent sets one of them, your value is
written. PCSX2, DuckStation and RetroArch are started with nothing written, so they fill in their
own defaults.

A first run creates the folders whose absence makes Azahar offer to import from Citra or Lime3DS,
and Eden offer to import another emulator's data, so neither offers it afterwards. Import first,
by starting the emulator yourself, if you want that.

## When it cannot be done

Only that target is refused, the others are applied, and the message asks you to start it once
yourself:

- gamescope is not installed or has no headless backend;
- emukeep has no way to start it: Ryubing's Flatpak, a frontend, RPCS3, shadPS4, or a generic
  target with no `[first_run]`;
- it ends without writing its config, or does not finish within the cap.

A run that fails, times out or is stopped (Ctrl-C, SIGTERM or a closed terminal) removes the config files that did
not exist before it, so the next `apply` starts again. After a stop, no further target is applied.

## With `launch` and `update`

[`launch`](launch.md) applies the target first, so the first game of a new install already has your
settings. A failed first run is logged and the game still starts; stopping it with Ctrl-C starts no
game. The failure is remembered in `~/.local/state/emukeep/first-run-failed/`, so later launches
start the game at once instead of waiting for it again: run `emukeep apply` to try again. Without
gamescope nothing is started, so that is not remembered.

[`update`](update.md) leaves an emulator with no config alone and asks you to run `emukeep apply`
first: it tests a new build against a copy of your config, and there is none to copy yet.

## With `doctor`

A missing config that a first run would create is a warning saying `apply` will start the emulator
once. A target that cannot be first-run stays missing, and a missing gamescope is also reported for
the machine.

## Generic targets

A generic target says how to start it in its file, with exactly one of `command` (a program and its
arguments) or `flatpak` (an app id):

```toml
# emulators/ppsspp.toml
first_run = { flatpak = "org.ppsspp.PPSSPP" }

[paths]
"ppsspp.ini" = { path = "~/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SYSTEM/ppsspp.ini", format = "ini" }
```

It runs in the nested display, with no Wayland session to reach, and is closed once every file your
intent writes exists. If they are not all there after 20 seconds (up to 40 if it opens no
window) it is closed anyway, as some emulators (PPSSPP) write their files only then. It is refused
when a file is still missing after the close.
