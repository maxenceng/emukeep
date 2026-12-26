# emukeep

Keep your own emulator settings across frontend resets, emulator updates and controller
changes. Working name; nothing is built yet.

## The problem

If you tune standalone emulators by hand under EmuDeck, RetroDECK or ES-DE, three things
undo that work without warning:

1. **Frontend resets.** EmuDeck's and RetroDECK's resets copy their template over the
   whole config file.
2. **Emulator updates.** A new build loads your old config and renames, drops or resets
   keys.
3. **Controller ids.** Bindings are saved against a device id (an SDL GUID, a Dolphin
   device string). When an emulator changes how it forms that id, your bindings stop
   matching the pad.

## The plan

Your settings live in one small intent file, separate from each emulator's config, and
emukeep writes them into each emulator's own format:

| Command | Does |
|---|---|
| `emukeep apply` | writes your settings into each config, leaves every other key alone |
| `emukeep check-update <emulator> <build>` | runs a new build on a copy of your config and lists the keys it changed, before you update |
| `emukeep update` | updates each emulator to its channel's build once check-update shows the build keeps your settings, re-applies them, and puts the old build back when anything fails |
| `emukeep rollback <emulator>` | puts back the build an emulator had before its last update, with its config |
| `emukeep pads` | lists bindings whose controller id matches no connected pad, and fixes them at launch |
| `emukeep prune` | lists per-game overrides that repeat what the emulator would read anyway and references to missing controller profiles, and with `--apply` removes them after backing each file up |

First targets: Cemu, Eden, Dolphin, RetroArch, Azahar, PCSX2 and DuckStation on Linux and
Steam Deck. A Decky Loader plugin for Game Mode may come later, if there is demand.

## Status

Planning. See [docs/use-case.md](docs/use-case.md) for the problem, evidence, acceptance
criteria and the attacks it survived, and [docs/tickets.md](docs/tickets.md) for the
first tickets.
