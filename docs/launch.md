# Launching

`emukeep launch <emulator> -- <emulator arguments>` starts an emulator the way your intent sets it
up. It replaces the `*-run.sh` launchers and `padquit`. Point ES-DE at it (see
[ES-DE](#es-de)) and every emulator starts through it.

```
emukeep launch dolphin -- -b -e "/roms/gc/Melee.rvz"
emukeep launch cemu -- -f -g "/roms/wiiu/Mario Kart 8.wua"
```

## What it does, in order

1. **Refuses** if that emulator runs: it rewrites its config when it exits, so a second start would
   lose what `launch` writes. Nothing is written, no hook runs and nothing starts. The exit code is 1.
2. **Applies the target**: a full `apply` of that one target, with the display profile that matches
   the display now, the layouts and the order of the players. Only the keys that differ are
   written. An emulator that was never run is [started once](first-run.md) first.
   A player whose pad is gone is [unplugged](layouts.md#a-player-whose-pad-is-gone) here, for a
   system with a layout. A keyboard or mixed player is left alone, and nothing is unplugged when
   no pad is listed.
3. **Fixes drifted pad bindings** (what `pads --fix` does for the target). A target AutoMap is on
   for in EmuDeck gets none, and that is logged: AutoMap on is EmuDeck's claim on those bindings,
   as it is for `pads --fix`. AutoMap itself runs only from EmuDeck's launchers, never under
   `emukeep launch`, so to have emukeep keep a target's bindings, turn AutoMap off for it in
   EmuDeck.
4. **Runs the pre-launch hooks**, the emulator's and then the game's.
5. **Adds the launch entries** of the emulator and of the game, and **starts the emulator**.

Only two things refuse a launch: the emulator runs, or there is nothing to start (no install found,
or a generic target that names no `start` command). Any other step that fails, whether an `apply`
that is refused or fails, a config that cannot be read, SDL3 that does not load, pads that cannot be
listed, a hook that fails or times out, or a game id that cannot be read, is written to
[launch.log](#launchlog) and the emulator starts with what is on disk. A check of `doctor`'s
`launch` feature that is missing is logged, and costs only the steps that need it: `apply` goes by
the checks of `apply` and the drift fix by those of `pads`, so a display profile that cannot be
matched stops `apply` and leaves the drift fix to run.

If the intent does not load, `launch` logs why and starts the emulator without launch entries.

## How the emulator starts

| Install | Started as |
|---|---|
| AppImage | the AppImage itself, never with `--appimage-extract-and-run` |
| Flatpak | `flatpak run [--env=...] <app id> ...` |
| Native or tarball | the binary found on `PATH`, or the unpacked executable |
| Generic target (PPSSPP, PrimeHack) | the `start` command its intent names |
| RPCS3, shadPS4 | the AppImage or Flatpak found, or the `start` command its intent names |

EmuDeck's launchers are never used. When several installs of an emulator exist, the first one is
started: AppImage, then Flatpak, then native.

An emulator with a controller quit hotkey is **`exec`ed**: the process of `emukeep launch` becomes
the emulator, so the PID ES-DE or Steam holds is the emulator's. Cemu and Azahar have none: `launch`
stays their **parent**, passes SIGTERM and SIGINT on to the emulator's process group and exits with
its exit code, and watches for the [quit combo](#the-quit-combo).

## Launch entries

Under `[launch]` of `emulators/<name>.toml`, for every launch of the emulator, and under
`[game.<id>.launch]` for one game, where the game's own entries come after the emulator's:

```toml
# emulators/eden.toml
[launch]
before = ["~/bin/sync-saves", "--quiet"]    # a pre-launch hook

[game.01007300020FA000.launch]
flatpak_env = { MANGOHUD = "1", MANGOHUD_CONFIG = "fps_limit=48" }   # flatpak run --env=...
args = ["-f"]                                # before the arguments after `--`
rom = "~/ROMs/switch/Astral Chain*.nsp"       # when the id cannot be read from the ROM
```

| Key | Meaning |
|---|---|
| `env` | Variables the emulator starts with. The game's win over the emulator's. |
| `args` | Arguments added before the ones after `--`. The emulator's, then the game's. |
| `flatpak_env` | Variables handed into a Flatpak's sandbox with `--env`, which the host's environment does not reach. Left out of an install that is not a Flatpak. |
| `before` | The pre-launch hook: a command and its arguments. |
| `rom` | A glob of the ROM's path (`/` or `~/` first), only in a game's table. `*` stays inside a folder, `**` does not, `?` is one character. |

**The ROM** is the last argument after `--` that names an existing file.

**Which game** is told by its native id where it can be read cheaply, else by `rom`:

- Switch (Eden, Ryubing): the title id in the ROM's file name or in the arguments; an update id is
  read as its game's.
- Wii U (Cemu): the title id after `-t`, or the one a `.wiiu` file holds.
- Dolphin: the Game ID in the header of an ISO, WBFS, WIA or RVZ.

A game that matches nothing gets no per-game entries. One game written twice in the intent, or two
games with the same `rom` glob, is refused when the intent loads (`apply` and `launch` both refuse
it), and `launch` then starts without launch entries. A ROM that two different globs match gets none
of them, and that is logged.

A generic target names how it starts in its file, beside `[paths]`:

```toml
# emulators/rpcs3.toml
start = ["~/Applications/rpcs3.AppImage"]
```

`start` is what `launch` starts. How `apply` starts a generic target that has no config yet is
its [`first_run`](first-run.md#generic-targets).

## Pre-launch hooks

`before = [command, args...]` runs before the emulator starts, the emulator's hook first. It gets
`EMUKEEP_ROM` (the ROM, empty when there is none) and `EMUKEEP_EMULATOR` (the target's name), and has
30 seconds, after which it and what it started are stopped. Its exit code, a failure to start it or
a timeout is logged, and the launch goes on. Its output is dropped. emukeep knows nothing of what a
hook does: that is how a save sync for a native port of a game can run before the emulator does.

## The quit combo

Cemu and Azahar have no controller hotkey to quit with. Hold **Share and Options** (`BTN_SELECT` and
`BTN_START`) together for **0.6 s** on any connected joystick and `launch` closes the emulator:

1. `WM_DELETE_WINDOW` to its X11 window, as its close button does. The window is found by the host
   pid of the X client that owns it, so a Flatpak emulator's window is never mistaken for another
   Flatpak app's.
2. If it has no X11 window, or still runs 4 s later, SIGTERM to its process group.
3. If it still runs 4 s after that, SIGKILL.

A press shorter than 0.6 s, or of only one of the two buttons, does nothing. A pad plugged in after
the start is picked up. The pads are read from their evdev nodes, so this works where SDL3 does not
load; reading `/dev/input/event*` needs the access your user already has to a pad.

## launch.log

Each launch appends its steps, warnings and failures to
`$XDG_STATE_HOME/emukeep/launch.log`, else `~/.local/state/emukeep/launch.log`, and the file is kept
under 1 MiB by dropping its oldest lines. A log that cannot be written is said once on stderr and
never blocks play.

## Time

The work before the start takes under 300 ms on a normal launch, and at most 1 s when the pads must
be listed inside a Flatpak's sandbox (that listing is cached, keyed on the connected devices, so the
next launch with the same pads does not list them again). A sandbox that has not listed the pads
0.6 s after the launch began is given up: that is logged, the steps that need the pads go without
them, and the emulator starts. `emukeep pads` waits as long as the sandbox needs and fills the same
cache.
Hooks are not counted, nor is a [first run](first-run.md): an emulator that has no config yet is
started once before its first game, which takes a few seconds and at most about a minute, and is not tried
again by `launch` once it failed. The log says how long it took (`ready to start after N ms`).

## ES-DE

The worked pair under `docs/examples/es-de/` points every v1 emulator at `emukeep launch`:
`files/es_find_rules.xml` tells ES-DE where `emukeep` is, and `files/es_systems.xml` gives each
system a command that goes through it. They are intent content files: copy the folder into your
intent dir (or merge its `emukeep.toml`) and `emukeep apply esde` places them in
`~/ES-DE/custom_systems/`.

`es_find_rules.xml` looks for `emukeep` on `PATH`, then at `~/.local/bin/emukeep`, `~/bin/emukeep` and
`~/Applications/emukeep`, in that order: add your folder if you installed it elsewhere.
`es_systems.xml` names that rule as `%EMULATOR_EMUKEEP%`. ES-DE takes a system defined there whole, in
place of the one it ships, so each system lists everything its own definition does: change the extensions,
the paths and the commands to match the ES-DE you run, and add the systems you use. `emukeep import`
reads `es_systems.xml` and never edits it.

The example's `wiiu` system starts an image (`.wua`, `.wud`, `.wux`, `.wuhb`) or an unpacked
`.rpx` with `-g`, its default. It also lists `.wiiu`, the `.wiiu` entries `emukeep import` writes
for Wii U base games, which its second command, `Cemu title id (emukeep)`, starts with `cemu -t`
through ES-DE's `%INJECT%`; import names that command in each entry's game list line, so keep the
label. `.tmd` is not listed, so a NUS dump kept in a folder ES-DE lists is not shown once for each
of its files.

ES-DE takes a system defined in `custom_systems/` whole in place of the one it ships, so the pair
lists the systems it defines in full: change the extensions, paths and commands to the ES-DE you run
and keep the systems you use. Steam shortcuts (Steam ROM Manager's) and `.desktop` entries are not
touched.
