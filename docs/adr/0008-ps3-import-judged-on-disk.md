# 8. The PS3 importer judges RPCS3 by the disk, and its doctor checks are warnings

Status: accepted

## Context

The PS3 importer (#61) installs PSN packages with `rpcs3 --headless --installpkg`. The research
for #56 read RPCS3's source and expected it to exit 0. Run on build `0.0.42-19759` against a
decoy home, it exits **134** on success and on failure alike: it aborts in a teardown assertion
(`Verification failed ... ~manual_typemap`) after the install. What went wrong is written only as
`·E` lines in `RPCS3.log` in its cache folder, which it rewrites each run. `rpcs3 --version` also
writes `games.yml` and rewrites that log in the config and cache folders it runs with, and it
needs a display.

An update installed over a base game rewrites `game/<id>/PARAM.SFO`, so the installed `CATEGORY`
can no longer tell whether the package was the game or its update.

Before this, only Switch had an importer, and every check of it that does not stop `import` as a
whole was a warning.

## Decision

- **RPCS3's exit status is ignored.** An install has happened when `game/<title id>/PARAM.SFO`
  was written during the run (and `USRDIR/EBOOT.BIN` is there for a base game). Otherwise the item
  fails with RPCS3's last `·E` or `·F` line and the path of its log, and what the run made is removed.
- **A package is a base game by its header's content type** (`5`, game executable, or no content
  type), read before RPCS3 runs, not by the `PARAM.SFO` it leaves.
- **Installed games come first among the packages of one item,** then updates and DLC, each kind in name
  order.
- **An item is held before RPCS3 is read:** running programs are checked first, as reading RPCS3 starts
  it once for its version.
- **The version is read with `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` in scratch,** so asking it
  never touches the user's RPCS3 folders, **else from the first line of RPCS3's log**
  (`RPCS3 v0.0.42-19759-ffc50905 Alpha | master`). `--version` builds RPCS3's Qt window code first
  and aborts with no display (the watch unit, a remote shell), `--headless` or not; the headless
  package install needs none. The log names the build that last ran, which every install rewrites.
  RPCS3 also aborts ("should never be run from a temporary location") when its config folder is
  under `/tmp`, after printing the version: the scratch is fine for `--version`, and an install
  uses the user's own folders.
- **The doctor's RPCS3, `dev_hdd0` and PS3Dec checks are warnings.** Without RPCS3 every PS3 item
  waits in the watch folder (changed with the PS4 importer, ADR 0009); without the others the items
  needing them fail and go to the failed folder; Switch and the other systems still import. The ES-DE ROM
  folder of a watched system stays missing, as before: ES-DE and EmuDeck make every system's
  folder, so its absence is a broken setup.
- **An importer can hold its system's items** for the next run (ES-DE or RPCS3 running) and
  **name an item's companions** (an image's `.dkey`), which the pass settles, consumes and fails
  with the item.
- **A licence goes to user `00000001`,** the one user RPCS3 creates and the one every guide names.
- **RPCS3 is handed the package file, and emukeep copies the licences and `.edat` files itself.**
  Handed a folder, RPCS3 installs every package in it and copies its `.rap` (16 bytes or more) and
  `.edat` files into `exdata`; isolating one package meant a folder beside it holding a link to it,
  and a full copy wherever hard links are not to be had (exFAT, the usual SD card format, has
  neither hard links nor symlinks): a 20 GB package doubled in space and time, uninterruptibly.
  Observed on build 19759 against a decoy home: `--installpkg <file.pkg>` installs that package
  alone, leaving another `.pkg` and a `.rap` beside it untouched; handed the folder, it logs
  "Successfully copied rap file" and "edat file" into `dev_hdd0/home/00000001/exdata/`. A
  different file of the same name already in `exdata` fails the package, as nothing would put it
  back. The Flatpak is given its folder read-only.
- **Import finds RPCS3 as the AppImage in `~/Applications` or the Flatpak `net.rpcs3.RPCS3` only.**
  A `start` or `process` that the intent's generic `rpcs3` target declares for `launch` and `apply`
  is not read: those are the two installs EmuDeck makes and #61 named, and a declared command line
  does not say where its `dev_hdd0` or log is. With a portable RPCS3 declared there, import still
  installs into the AppImage's or the Flatpak's; `docs/import.md` says so.
- **PS3Dec and `7z` get a long time limit for one image,** as a 50 GB disc takes minutes
  (`import/ps3/mod.rs` `Waits::image`).

## Consequences

A future RPCS3 that exits 0 changes nothing. One that writes nothing new into an already-installed
game's folder when it reinstalls the same package would fail that reinstall; a base game already
installed with its `EBOOT.BIN` is never handed to RPCS3, so only a repeated update or DLC can meet
it. Reading the version costs one RPCS3 start (well under a second) per `import` and `doctor`.
