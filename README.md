# emukeep

[![CI](https://github.com/maxenceng/emukeep/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/maxenceng/emukeep/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/maxenceng/emukeep)](https://github.com/maxenceng/emukeep/releases/latest)
[![License: GPL-3.0](https://img.shields.io/github/license/maxenceng/emukeep)](LICENSE)

Keep your own emulator settings across frontend resets, emulator updates and controller changes,
on Linux desktop and Steam Deck.

## The problem

If you tune standalone emulators by hand under EmuDeck or ES-DE, three things undo that work
without warning:

1. **Frontend resets.** EmuDeck's reset copies its template over the whole config file.
2. **Emulator updates.** A new build loads your old config and renames, drops or resets keys.
3. **Controller ids.** Bindings are saved against a device id (an SDL GUID, a Dolphin device
   string). When an emulator changes how it forms that id, or the pad moves from USB to Bluetooth,
   your bindings stop matching the pad.

## How it works

You write the settings you care about in a small **intent dir**, in TOML, apart from every
emulator's own config:

```toml
# ~/.config/emukeep/emulators/dolphin.toml
["GFX.ini".Settings]
InternalResolution = 3
```

`emukeep apply` writes them into each emulator's own files and leaves every other key alone. Run
it again after a reset, and your settings are back.

- [The intent dir](docs/intent.md): every table and key you can write
- [Coming from EmuDeck](docs/emudeck.md): the steps for a setup that already works

## Commands

| Command | Does |
|---|---|
| [`emukeep doctor`](docs/intent.md#check-it) | says, per feature, whether it can be used here and what is missing; changes nothing |
| [`emukeep apply`](docs/intent.md#check-it) | writes your settings into each emulator's files; `--dry-run` lists them only |
| [`emukeep launch <emulator> -- <args>`](docs/launch.md) | applies your settings for the display and pads connected now, then starts the emulator |
| [`emukeep pads`](docs/launch.md#what-it-does-in-order) | lists bindings whose controller is not connected or changed its id; `--fix` rewrites the changed ones |
| [`emukeep check-update <emulator>`](docs/check-update.md) | runs a new build on a copy of your config and lists the settings it would lose |
| [`emukeep update`](docs/update.md) | updates each emulator once that check passes, and applies your settings again |
| [`emukeep rollback <emulator>`](docs/update.md#rollback) | puts back the build from before the last update, with its config |
| [`emukeep prune`](docs/prune.md) | lists per-game settings that change nothing; `--apply` removes them after a backup |
| [`emukeep import`](docs/import.md) | puts downloaded Switch, PS3, PS4 and Wii U games into your library |
| [`emukeep merge-discs`](docs/merge-discs.md) | makes each multi-disc game one entry in ES-DE |

## Supported emulators

`doctor`, `apply` and `launch` cover every emulator below.
`rollback` covers those `update` does. `merge-discs` works where the emulator that ES-DE starts
[reads `.m3u`](docs/merge-discs.md#where-it-merges): Dolphin, DuckStation and some RetroArch cores.

| Emulator | Layouts | `pads` | `check-update`, `update` | `prune` | `import` | Run on | Settings read for |
|---|---|---|---|---|---|---|---|
| Cemu | `wiiu` | yes | yes | yes | `wiiu` | 2.6 | no settings table |
| Eden | `switch` | yes | Flathub | yes | `switch` | 0.2.1 | 0.0.3-rc1 to 0.2.1 |
| Dolphin | `gamecube`, `wii` | yes | Flathub | yes | no | 2612 | 2407 to 2612 |
| RetroArch | `retropad` | yes | Flathub | yes | no | 1.22.2 | 1.19.1 to 1.22.2 |
| Azahar | `3ds` | yes | yes | yes | no | 2128.0-alpha1 | 2120 to 2128.0-alpha1 |
| PCSX2 | `ps2` | yes | yes | yes | no | 2.9.253 | 1.7.2187 to 2.9 |
| DuckStation | `ps1` | yes | yes | yes | no | 0.1-13330 | up to 0.1-13173 |
| Ryubing | `switch` | yes | yes | yes | no | Canary 1.4.18 | 1.3.3 to Canary 1.4.18 |
| RPCS3 | no | no | no | no | `ps3` | 0.0.42-19759 | no settings table |
| shadPS4 | no | no | no | no | `ps4` | 0.21.0 | no settings table |
| PPSSPP | no | no | no | no | no | 2.0.2 | no settings table |
| PrimeHack | no | no | no | no | no | 1.0.9 | no settings table |

- **Layouts**: the systems whose [controller layout](docs/layouts.md) emukeep writes for it.
- **`check-update`, `update`**: *yes* is the emulator's AppImage or its Flatpak from Flathub, except
  Ryubing's Flatpak, which is not supported. *Flathub* is the Flatpak only; another build can be
  checked with `--build`, and is not updated.
- **Run on**: the version `doctor` and `apply` were run against, on an empty home, on a Linux
  desktop in December 2026. That is all it covers: not the other commands, and not a Steam Deck.
- **Settings read for**: the versions whose source was read for the names of values
  (`resolution_setup = "2x"`) and for renamed keys. On a newer version emukeep still writes plain
  values, except on a key it knows was renamed in the past, such as Azahar's `use_vsync`: its name
  there is not known. If your intent has such a key, or a name it cannot vouch for there, it refuses that
  emulator and writes none of its settings; on Dolphin, Eden and RetroArch, a display profile's
  `aspect` is such a name too. DuckStation's are taken to hold for newer builds.
- **No settings table**: values are written as you write them.

PPSSPP and PrimeHack have no adapter of their own: your intent says where their files are, as it can
for [any emulator with an INI, YAML, JSON or TOML config](docs/intent.md#an-emulator-emukeep-does-not-know).

| Frontend | Settings | Files placed | Used for |
|---|---|---|---|
| EmuDeck | yes | no | its own settings, such as [turning AutoMap off](docs/emudeck.md#5-turn-automap-off) |
| ES-DE | no | yes | `custom_systems/`, to [start games through emukeep](docs/launch.md#es-de) |

## Install

Build it from source. The v0.1.0 release was made before any of these commands existed, so its
binary does none of this.

You need [rustup](https://rustup.rs), which fetches the Rust version the project pins, and a C
linker (`gcc` or `clang`).

```
git clone https://github.com/maxenceng/emukeep
cd emukeep
cargo build --release --locked -p emukeep
install -Dm755 target/release/emukeep ~/.local/bin/emukeep
emukeep doctor
```

That binary needs a glibc as new as the one it was built with. To build one on a desktop for a
Steam Deck, use `make release` instead, which targets glibc 2.31 and needs `zig` and
`cargo-zigbuild`. Copy `target/x86_64-unknown-linux-gnu/release/emukeep` to the Deck.

`doctor` names the other tools each feature needs. The main one is `gamescope`, for `check-update`,
`update` and an emulator's [first run](docs/first-run.md).

## More

The [docs site](https://maxenceng.github.io/emukeep/) has every page. To work on emukeep, start from
the [roadmap](docs/roadmap.md) and the [use case](docs/use-case.md). Licensed under
[GPL-3.0-or-later](LICENSE).
