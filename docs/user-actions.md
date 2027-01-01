# User actions

What a user can do with emukeep, and the command that tries it on the build in this checkout. A
change is tried here before it is reviewed: run the rows it touches, and one of the unhappy cases.
A test fails when a command has no row.

## On a throwaway home

`make try` runs emukeep on a made-up home in `target/try-home`, in a sandbox (it needs `bwrap`, which
Flatpak installs too) where that home stands in place of the real one. There is no network, no pad and no
real emulator, so any command is safe to try. The home holds PCSX2 as a stand-in, an intent of one key, a game file with a setting
that changes nothing, ES-DE with a two-disc game, and a Wii U download. It is kept between runs;
`FRESH=1` makes it anew. `scripts/try-emukeep.sh` exits with emukeep's own code, or 2 when it could not be
tried. `pads` still needs this machine's libSDL3.

| A user can | Try it | What shows it works |
|---|---|---|
| See what is ready and what is missing | `make try FRESH=1 ARGS="doctor"` | each feature with its checks, a fix under each one missing, exit 1 while something is missing |
| See what `apply` would write | `make try ARGS="apply --dry-run"` | the file and the key; `PCSX2.ini` is unchanged |
| Write their settings | `make try ARGS="apply"` | `written`, then `unchanged` when run a second time |
| Find and remove settings that change nothing | `make try ARGS="prune"`, then `make try ARGS="prune --apply"` | the redundant key, then the backup folder |
| List their pads' bindings | `make try ARGS="pads"` | `none connected`, and each binding with its file and player |
| Start an emulator with their settings | `make try ARGS="launch pcsx2 -- /roms/game.iso"` | the stand-in prints the arguments it was given |
| Merge a game's discs | `make try ARGS="merge-discs --dry-run"`, then `make try ARGS="merge-discs"` | `merged Game (USA)`, and nothing left to merge when run again |
| Bring in a download | `make try ARGS="import"` | the game is in `roms/wiiu` and gone from `Downloads/wiiu` |
| Update their emulators | `make try ARGS="update"` | a warning that GitHub is not reachable, and why PCSX2 is not one emukeep updates |
| Learn what an update would do | `make try ARGS="check-update pcsx2 --candidate"` | refused, naming gamescope as missing |
| List the Flatpaks emukeep does not update | `make try ARGS="update --list-other-flatpaks"` | nothing and exit 0, as the sandbox has no Flatpak |
| Go back to the build before an update | `make try ARGS="rollback pcsx2"` | refused with the reason, as no update was made here |

To try another case, edit the files of `target/try-home` between two commands. Unhappy cases worth
a run: a broken intent file, an emulator that is not installed, a read-only config folder.

## On the real machine

What the sandbox leaves out. Ask the owner of the machine before running one: all but `pads` start
real emulators, and the updates download them.

| A user can | Try it | What shows it works |
|---|---|---|
| Use an emulator that was never run | `make check-real TARGETS="pcsx2"` | `passed`, and `the real home is unchanged` |
| See their connected pads | `emukeep pads` | each pad connected, and its bindings as ok, drifted, stale or unknown; it writes nothing without `--fix` |
| Learn what an update would do to their settings | `emukeep check-update pcsx2 --candidate` | each entry of the intent as kept, renamed, dropped, reset or changed; their files are not touched |
| See which Flatpaks their own timer would update | `emukeep update --list-other-flatpaks` | one `user` or `system` ref per line, none of an emulator the intent names and emukeep can test; nothing is written |
| Update their emulators | `emukeep update pcsx2` | it changes the real install: only on a machine whose owner wants the update |
