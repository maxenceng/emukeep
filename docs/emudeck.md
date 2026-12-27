# Coming from EmuDeck

For a setup EmuDeck installed and that already works. You keep EmuDeck, your emulators, saves and
configs; emukeep takes over your settings, then the launches, then the updates. Stop after any step
and what you have done so far still works.

emukeep does not read your current settings into an intent. You write down the ones you changed
yourself and want kept, a few at a time.

## 1. Write a small intent

Pick one emulator and one or two settings you always have to put back. The names are the ones in the
emulator's own config file.

```toml
# emulators/dolphin.toml
["GFX.ini".Settings]
InternalResolution = 3
```

Save it as `~/.config/emukeep/emulators/dolphin.toml`. [The intent dir](intent.md) lists the files
of every emulator, and everything else you can write.

## 2. Ask what is missing

```
emukeep doctor
```

It changes nothing. Look at `apply / prune` first: each line that says *missing* has a fix under it.

## 3. See what would change

```
emukeep apply --dry-run
```

Each file and key that would be written is listed. `unchanged` means your config already holds what
you asked for.

## 4. Apply

Close the emulator, then:

```
emukeep apply
```

Start the emulator the way you always do and check the setting. From here, add settings and
emulators as you need them, and run `emukeep apply` again.

## 5. Turn AutoMap off

EmuDeck's AutoMap rewrites the controller bindings of Dolphin, Cemu and Ryubing at each start
through an EmuDeck launcher. While it is on for one of them, emukeep refuses to write its layout or
fix its pad ids. Skip this step if you are happy with AutoMap.

Turn it off in the same intent that brings your own layout, so you are never without bindings. With
the EmuDeck app closed:

```toml
# emukeep.toml
[frontend.emudeck."settings.json".automap]
dolphin = false

[layout.gamecube]
[hotkeys]
```

```toml
# emulators/dolphin.toml
["GFX.ini".Settings]
InternalResolution = 3
```

An empty `[layout.gamecube]` writes emukeep's default layout, and an empty `[hotkeys]` writes
EmuDeck's usual combos. Connect your controller before `emukeep apply`: most layouts need its id. For
Cemu add `cemu = false` and a `[layout.wiiu]`; for Ryubing `yuzu = false` and a `[layout.switch]`.
Each also needs its file under `emulators/`, which may be empty. See
[controller layouts](layouts.md).

## 6. Start games through emukeep

ES-DE starts EmuDeck's launcher scripts. Point it at [`emukeep launch`](launch.md) instead, and each
start applies your settings for the screen and controllers connected right then.

1. Install `emukeep` in `~/.local/bin`, `~/bin` or `~/Applications`, where the find rule looks.
2. Copy the two files of `docs/examples/es-de/files/` into `~/.config/emukeep/files/`.
3. Open `es_systems.xml` and keep only the systems you want to change. ES-DE takes each system in it
   whole, in place of its own.
4. Add this to `emukeep.toml`, then run `emukeep apply esde`:

```toml
# emukeep.toml
[frontend.esde]
place = ["es_find_rules.xml", "es_systems.xml"]
```

If you already have files in `~/ES-DE/custom_systems/`, merge them into those two first: the
placed files replace them.

PPSSPP and PrimeHack need a [file of their own](intent.md#an-emulator-emukeep-does-not-know) with a
`start` command before `launch` can start them. Steam shortcuts made by Steam ROM Manager are not
changed, and still go through EmuDeck's launchers.

To go back, remove `[frontend.esde]` from the intent and the two files from
`~/ES-DE/custom_systems/`.

## 7. Update through emukeep

```
emukeep check-update cemu --candidate   # try the next build on a copy of your config
emukeep update cemu
```

`update` replaces a build only when the check shows it keeps your settings, and
`emukeep rollback cemu` puts the old one back. `emukeep update --install-timer` does it weekly. It
covers AppImages and Flatpaks from Flathub; the Ryubing that EmuDeck unpacks in
`~/Applications/publish` is neither, and stays yours to update. See [update](update.md).

## What EmuDeck still does

- **Reset configuration** copies EmuDeck's template over an emulator's whole config and keeps a
  `.bak`. emukeep does not prevent it. Run `emukeep apply` afterwards: what your intent names comes
  back, and everything else is EmuDeck's default.
- **EmuDeck's update** leaves config files that exist alone, so it does not undo your settings. A
  new emulator build can, and EmuDeck does not test one against your config first. Update emulators
  with `emukeep update` where it covers them.
- **EmuDeck's settings**: the app writes `settings.json` again when you change something in it. If
  you turn AutoMap back on there, the next `emukeep apply` turns it off.
