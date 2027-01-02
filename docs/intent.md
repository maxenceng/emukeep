# The intent dir

The intent dir holds the settings you want kept, and nothing else. emukeep writes them into each
emulator's own files and leaves every key you do not name as it finds it.

There is one exception. When you take a game's controller layout out of the intent, `apply` removes
the Eden player lines that carry emukeep's own profile name for that game
([a game's layout you take out](layouts.md#a-games-layout-you-take-out)).

```text
~/.config/emukeep/
├── emukeep.toml            shared: frontends, display profiles, layouts, updates, import
├── emulators/
│   ├── dolphin.toml        one file per emulator, named as below
│   └── pcsx2.toml
└── files/                  patches, codes, graphic packs and mods to place
```

emukeep looks for it at `--intent <dir>`, else `EMUKEEP_INTENT`, else `$XDG_CONFIG_HOME/emukeep`,
else `~/.config/emukeep`. Every part is optional.

Everything in the intent is **pinned**: [`prune`](prune.md) never removes a setting it names, and
[`check-update`](check-update.md) checks that a new build keeps your native entries.

## Check it

| Command | Does |
|---|---|
| `emukeep doctor` | says what each feature needs and what is missing |
| `emukeep apply --dry-run` | lists each key that would change, and writes nothing |
| `emukeep apply` | writes them; name targets to write only those |

A table or key of emukeep's own that it does not know is refused with its file and line, and then
nothing is written: every problem in the intent is listed at once. The names of an emulator's
sections and keys are not checked, so a misspelled one is written as it is: compare them with the
emulator's file. `apply` also refuses an emulator that is
running, as most rewrite their config when they exit; the other targets are still written.

## Settings of an emulator

`emulators/<name>.toml` names a **file**, a **section** and a **key**, as the emulator writes them.
Each is a **native entry**. A file without sections has its keys directly under it.

```toml
# emulators/dolphin.toml
["GFX.ini".Settings]
InternalResolution = 3
MSAA = { unset = true }          # the key must not be there

["Dolphin.ini".Core]
CPUThread = true
```

```toml
# emulators/retroarch.toml
["retroarch.cfg"]
video_driver = "vulkan"

["Flycast.opt"]                  # the options of one core
reicast_internal_resolution = "1280x960"
```

- A value is a string, a number or a boolean. Quote names that hold a dot, a space or a slash.
- You name the file, not its path: emukeep finds it for an AppImage, a Flatpak or a native install.
- Where an emulator stores a choice as a number, some keys take its **name**, which emukeep
  translates for the installed version. A number on such a key is written with a warning, as another
  version can give it another meaning. In `GFX.ini`, `ShaderCompilationMode =
  "asynchronous_ubershaders"` is such a name. On a version newer than emukeep has read, a name is
  refused, and none of that emulator's settings are written. So is any entry, even a plain
  value, on a key emukeep knows was renamed in the past, such as Azahar's `use_vsync`: its name there
  is not known.

| File | Files it names | Game id |
|---|---|---|
| `cemu.toml` | `settings.xml`, `controllerProfiles/controller0.xml`...; a game's `gameProfile.ini` | `00050000101c9500` |
| `eden.toml` | `qt-config.ini`; a game's `custom.ini` | `01007300020FA000` |
| `dolphin.toml` | `Dolphin.ini`, `GFX.ini`, `GCPadNew.ini`, `WiimoteNew.ini`, `Hotkeys.ini`; a game's `GameSettings.ini` | `GALE01` |
| `retroarch.toml` | `retroarch.cfg`, `<Core>.cfg`, `.opt` and `.rmp`, `<Core>/<folder>.cfg`...; a game's `<Core>.cfg`, `.opt` and `.rmp` | `Sonic Adventure (USA)` |
| `azahar.toml` | `qt-config.ini`; a game's `custom.ini` | `0004000000033500` |
| `pcsx2.toml` | `PCSX2.ini`; a game's `GameSettings.ini` | `SLUS-21269_28703748` |
| `duckstation.toml` | `settings.ini`; a game's `GameSettings.ini` | `SLUS-00594` |
| `ryubing.toml` | `Config.json`, global and per game ([what its numbers mean](ryubing.md)) | `01007300020fa000` |
| `rpcs3.toml` | the files its `[paths]` declare; patches only per game | `BLES00335` |
| `shadps4.toml` | the files its `[paths]` declare; patches only per game | `CUSA00207` |

## Settings of one game

`[game.<id>]` holds what only that game gets. The id is the emulator's own, in the form above; the
wrong case, or the id of an update or a DLC, is refused. `label` is for you to read.

```toml
# emulators/pcsx2.toml
["PCSX2.ini"."EmuCore/GS"]
upscale_multiplier = 2

[game.SLUS-21269_28703748]
label = "Bully"

[game.SLUS-21269_28703748."GameSettings.ini"."EmuCore/GS"]
upscale_multiplier = 4
```

`[game.<id>.launch]` and the emulator's own `[launch]` add variables, arguments and a hook to a
start: `env`, `args`, `flatpak_env`, `before`, and `rom` for a game. See
[launch entries](launch.md#launch-entries).

## Patches, codes, packs and mods

These are **content files**. `place` copies a file or a folder from `files/` to where the emulator reads it. `enable` turns one
on by its name, one you placed or one the emulator already has. Both go at the top of the file, for
all games, or under `[game.<id>]`.

```toml
# emulators/cemu.toml
place = ["graphicPacks/MyPack"]
enable = ["MyPack", { name = "BreathOfTheWild/Graphics", presets = { Shadows = "High" } }]
```

```toml
# emulators/pcsx2.toml
[game.SLUS-21269_28703748]
place = ["patches/bully.pnach"]
enable = ["60 FPS"]
```

| Emulator | `place` | `enable` | For |
|---|---|---|---|
| Cemu | a graphic pack's folder | a pack, with `presets` | all games |
| Eden | a mod's folder | a mod | a game |
| Dolphin | a file of Gecko or Action Replay codes | a code | a game |
| RetroArch | `<Core>/<any name>.cht` or `.slangp` | not available: placing is enough | a game |
| Azahar | a cheat `.txt`, or a folder in `mods/` or `textures/` | a cheat | a game |
| PCSX2 | a `.pnach` | a patch or a cheat | a game |
| DuckStation | a `.cht` | a patch or a cheat | a game |
| Ryubing | a mod's folder, or a cheat file named by its build id | a mod or a cheat | a game |
| RPCS3 | `<serial>_patch.yml` | a patch, for a game | both |
| shadPS4 | `<folder>/<file>.xml` | a patch, for a game | both |
| Generic target | any file, into its `content_dir` | not available | all games |

- For PCSX2 and DuckStation, a file whose folder under `files/` is named `cheats` holds cheats, and
  any other holds patches.
- For RPCS3, shadPS4 and Ryubing's cheats, a game you `enable` one for has exactly the ones you
  enable, and its others are turned off. For Azahar's cheats that takes placing the cheat file too:
  `enable` alone leaves on the cheats that are on.
- In a Cemu pack's `presets`, the category `""` is the one for presets the pack gives no category.

## Display profiles

A profile picks a resolution for the screen you play on. `apply` and `launch` try them in the order
of the file and use the first that matches, else `default`, which must be there. `--profile <name>`
or `EMUKEEP_PROFILE` forces one.

```toml
# emukeep.toml
[profile.handheld]
match = { device = "deck-handheld" }
target = "display"
docked = false

[profile.ultrawide]
match = { device = "desktop", aspect = "21:9", min_height = 1440, gpu = "discrete" }
target = "1440p"
aspect = "display"

[profile.ultrawide.dolphin."GFX.ini".Settings]
MSAA = "0x00000004"

[profile.default]
target = "1080p"
aspect = "native"
docked = true
```

| Key | Values |
|---|---|
| `match.device` | `deck-handheld`, `deck-docked`, `desktop` |
| `match.min_height`, `match.max_height` | the output's height in pixels |
| `match.aspect` | a ratio such as `"21:9"` |
| `match.gpu` | `deck-lcd`, `deck-oled`, `discrete`, `integrated` |
| `target` | a height such as `"1440p"`, or `"display"` for the output's own; each emulator gets the smallest scale that reaches it |
| `aspect` | `"display"` to fill the screen, `"native"` for the console's |
| `docked` | whether a Switch emulator runs docked |
| `<emulator>."<file>".<section>` | settings only this profile writes |

All the rules of a `match` must hold. A setting may be in a profile or in the emulator's file, not
in both, and neither may set a key that `target`, `aspect`, `docked` or a layout already writes.
On a version newer than emukeep has read
([the README](https://github.com/maxenceng/emukeep#supported-emulators) says up to which), `aspect`
makes `apply` refuse Dolphin, Eden and RetroArch, so leave it out of the profile there. `target` is
skipped with a warning, except on RetroArch, which still gets it. RPCS3, shadPS4 and generic targets
have no scale emukeep knows: give them the settings themselves.

## Controllers

```toml
# emukeep.toml
players = ["playstation", "steam"]

[layout.gamecube]
z = "r1"

[hotkeys]
quit = ["back", "start"]
```

```toml
# emulators/dolphin.toml
# Nothing to set: the file says the intent has Dolphin, which the layout needs.
```

`[layout.<system>]` has the controls of a system, with `nintendo`, `keep_keyboard`, `motion`,
`family.<family>` and `game.<id>`. A layout is written only for a system you give a table, and
hotkeys only when there is a `[hotkeys]` table. See [controller layouts and hotkeys](layouts.md) and the
[controls of each system](layouts.md#the-controls-of-each-system).

## Frontends

```toml
# emukeep.toml
[frontend.emudeck."settings.json".automap]
dolphin = false

[frontend.esde]
place = ["es_find_rules.xml", "es_systems.xml"]
```

`[frontend.emudeck]` takes settings, in `settings.json` and `settings.sh`. `[frontend.esde]` takes
files to place in `~/ES-DE/custom_systems/`. See [coming from EmuDeck](emudeck.md).

## Updates, discs and imports

```toml
# emukeep.toml
[update.pcsx2]
channel = "preview"

[multidisc.groups.psx]
"Some Game" = ["Some Game (Disc 1) (Red).chd", "Some Game (Disc 2) (Blue).chd"]

[import.watch]
switch = "~/Downloads/switch"

[import.switch]
keep_old_updates = true

[import.tools]
nsz = "~/.local/bin/nsz"
ps4-pkg-tool = "~/.local/bin/ps4-pkg-tool"
```

| Table | Keys | More |
|---|---|---|
| `[update.<emulator>]` | `channel`, `pin` | [check-update](check-update.md) |
| `[multidisc.groups.<system>]` | a game's name and its discs in order | [merge-discs](merge-discs.md#which-discs-are-a-set) |
| `[import.watch]` | `switch`, `ps3`, `ps4`, `wiiu`: the folder to watch | [import](import.md#watch-folders) |
| `[import.switch]` | `keep_old_updates` | [import](import.md#switch) |
| `[import.tools]` | `nsz`, `ps4-pkg-tool`: where the program is | [Switch](import.md#switch), [PS4](import.md#ps4) |

The channels are `stable` (the default) and `preview` for Cemu, Azahar, PCSX2 and DuckStation, and
`stable` and `canary` for Ryubing. A Flatpak follows the branch it is installed from.

## An emulator emukeep does not know

Any other emulator is a **generic target**: say where its files are, and emukeep writes your
settings into them. It has no settings per game, layouts, `pads`, `check-update` or `update`.

```toml
# emulators/ppsspp.toml
start = ["flatpak", "run", "org.ppsspp.PPSSPP"]
first_run = { flatpak = "org.ppsspp.PPSSPP" }
content_dir = "~/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/Cheats"
place = ["ULUS10041.ini"]

[process]
name = "PPSSPPSDL"
flatpak = "org.ppsspp.PPSSPP"

[paths]
"ppsspp.ini" = { path = "~/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SYSTEM/ppsspp.ini", format = "ini" }

["ppsspp.ini".Graphics]
InternalResolution = 4
```

| Key | Meaning |
|---|---|
| `[paths]` | each file's name in this intent, with its `path` (from `/` or `~/`) and `format`: `ini`, `yaml`, `json` or `toml` |
| `[process]` | how to tell it runs: a process `name`, a `flatpak` app id, or both |
| `start` | what `launch` starts: a program and its arguments |
| `first_run` | how `apply` starts it once when it has no config yet: `command` or `flatpak` ([first run](first-run.md#generic-targets)) |
| `content_dir` | the folder `place` copies into, keeping the path under `files/` |

RPCS3 and shadPS4 take the same keys, except `first_run`, for their settings: start each once
yourself before the first `apply`.
