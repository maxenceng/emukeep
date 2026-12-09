# Draft tickets

Not filed yet. Each `##` is one issue: the heading is its title, the text under it its body.
AC numbers refer to [use-case.md](use-case.md#acceptance-criteria).

## Spike: choose the intent-file format and the repo split

Decide the format of the intent file (the user's settings, separate from each emulator's
config) and how it maps to INI, XML and JSON configs. Decide whether emukeep grows out of
`maxenceng/emuscripts` or is a new public repo that uses emuscripts as its first intent
file. emuscripts has hard-coded paths and personal tuning.

## `emukeep apply`: write the intent file into each emulator's config, keeping other keys

Writes every key the intent file sets and leaves every other key as the emulator or
frontend set it. Replaces `controller_ds4.py` and `install.sh --configure`;
`emu-update.sh` calls it. Covers AC1, AC2, AC10.

## `emukeep pads`: report and auto-fix stale controller ids at launch

Lists connected controllers with each emulator's GUID form and every binding whose device
id matches no connected pad. GUID rules are tied to emulator version ranges.
`--fix --yes` is called by the launch wrappers, replacing `padmode.py`. Covers AC6, AC7.

## `emukeep check-update` for AppImage emulators, wired into `emu-update.sh`

Runs a candidate build on a scratch copy of the config, closes it gracefully, and reports
renamed, dropped and reset keys. `emu-update.sh` holds back an update that touches a key
the intent file sets and sends a notification. Which emulators write on start and which on
exit is open (n127). Covers AC3, AC4, AC5.

## Spike: run a candidate Flatpak build against a scratch config

Eden, Dolphin and RetroArch are Flatpaks that update in place. Find out whether a pinned
commit or parallel install can run against a scratch config dir (n117), so `check-update`
can cover them.

## `emukeep prune` for per-game overrides and missing profile references

Second priority; serves other EmuDeck users first. Lists per-game overrides equal to the
effective global value and per-game files pointing at missing profiles. Dry run by
default, never prunes pinned keys, treats RetroArch remaps as first-match (n110).
Covers AC8, AC9.
