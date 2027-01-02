# import

`emukeep import` takes games you downloaded into a watch folder and puts them in the emulation
library, then runs [merge-discs](merge-discs.md). It replaces `emu_import.py` and its systemd units.

```
emukeep import                      # a pass over every watch folder
emukeep import Game.nsp Pack.zip    # these now, without waiting for them to settle
emukeep import --system ps4 ~/x.pkg # a path that is in no watch folder
emukeep import --install-watch      # run it when a watch folder changes
```

Each system has its own importer, and `switch`, `ps3`, `ps4` and `wiiu` have one (see
[Switch](#switch), [PS3](#ps3), [PS4](#ps4) and [Wii U](#wii-u)): a system with no importer is
listed as not supported yet and its watch folder is left
completely untouched. Nothing in it is extracted, moved to the failed folder or trashed.
`emukeep doctor` lists the same.

## Watch folders

`[import.watch]` in `emukeep.toml` maps a system (`switch`, `ps3`, `ps4`, `wiiu`) to a folder, an
absolute path or one under `~/`:

```toml
[import.watch]
switch = "~/Downloads/switch"
wiiu = "/mnt/games/incoming/wiiu"
```

With no `[import.watch]` the defaults are `~/Downloads/switch`, `ps3`, `ps4` and `wiiu`. A table
that lists some systems watches only those. An unknown system, a folder that is not a string and a
folder that is not absolute are refused when the intent loads, with their place in the file.

## Waiting for downloads

An item (a file or a folder) is touched only once it is **settled**: nothing in it changed for more
than 20 seconds and it holds no partial download (`.part`, `.crdownload`, `.tmp`, `.download`,
`.!qb`, `.aria2`, `.opdownload`), and no sibling of its own name carries one of those suffixes
(`<name>.aria2`, or the `<name>.part` a browser writes beside the empty file it makes first). Hidden entries (names starting with
`.`) are ignored. While an item was changed in the last 10 minutes, the run passes again every 15
seconds; it stops when none is, or after 6 hours, and the next run goes on. Paths named on the
command line skip the wait, but a partial download is refused.

## Archives

`.zip`, `.7z` and `.rar` archives, multi-part included (`.part1.rar` with `.part2.rar`, `.rar`
with `.r00`, `.7z.001`, `.zip.001`, `.001`), are extracted with your `7z` into a hidden scratch
folder in the watch folder, so it is on the same filesystem. Extraction waits until every part is
settled, a later part still under a partial suffix (`Game.7z.002.crdownload`) included, and a
later part is never opened on its own. Only parts of the same kind make a set: `Game.rar` takes
`Game.r00`, never `Game.zip.002`, and a bare `Game.002` belongs to `Game.001`, not `Game.7z.001`.

- `7z` fails (a truncated archive exits 2 with "Unexpected end of archive"): the archive and every
  part go to the failed folder, with `7z`'s last line as the reason.
- The importer finds nothing usable: the same, with "archive contained no recognised game files".
- `7z` is not installed: the archive fails naming `7z`; loose files still import. emukeep only
  looks for `7z` on `PATH`; it never installs or fetches it.
- Success: the archive and all its parts go to the Trash, and the log notes the extra files the
  importer ignored.

## What becomes of an item

- **Imported:** the source goes to the Trash.
- **Already in the library:** logged as skipped, and the source goes to the Trash.
- **Not recognised, or everything in it failed:** the whole item (an archive with all its volumes)
  goes to `~/Downloads/emu-import-failed/<system>/`, with ` (2)`, ` (3)` added when the name is
  taken, since that is what a retry starts from. Each reason goes to the log and the notification.
- **Some of it imported, some failed:** the failed files go to the failed folder, and the rest of
  the item goes to the Trash.

The Trash is the freedesktop one, written by emukeep itself: `files/` and `info/<name>.trashinfo`
in the home trash for a file on its filesystem, `$topdir/.Trash-$uid` for a file on another mount.
When neither can be written the file stays where it is and the run warns; the run does not go
back to it until the next run. Nothing is deleted.

## Every run

- A lock under `$XDG_STATE_HOME/emukeep/` keeps two runs apart. A second run exits 0 and says
  another import is running.
- Every detail goes to `$XDG_STATE_HOME/emukeep/import.log` with the time (UTC).
- One desktop notification sums the run up ("Game import: N done, M failed", each item, and
  "Restart ES-DE (or Rescan its library) to see new games"). Nothing is sent when nothing happened.
  Without `notify-send` the log says so and the run still imports.
- `merge-discs` runs after the run, when ES-DE is installed. If it refuses (ES-DE is running) that
  is logged and the import does not fail.
- Ctrl-C or SIGTERM (a stopped service) leaves each item either fully imported or in its watch
  folder, and removes the scratch folder.
- What a killed run left is dealt with first: see [After a killed run](#after-a-killed-run).
- An item that fails still exits 0, as it is reported and recoverable from the failed folder. A
  refusal (a doctor check missing, a path in no watch folder, a system with no importer, old units)
  exits 1.

## After a killed run

- **An update swap that was cut short** (PS4 and Wii U) is finished before any item, whether the run
  goes over the watch folders or takes paths named on the command line. A staged update
  (`.<name>.emukeep-new`, the whole new one) newer than the installed one, or with none installed, is
  put in place and the log says so; the old one goes to the Trash. A staged update that is not newer
  goes to the Trash. An old update still set aside (`<name> (replaced <version>)`) after its
  replacement was put in place goes to the Trash. With none installed, the set-aside one is put back
  when the staged one cannot take its place, or when there is no staged one; a dump alone under a Cemu
  game path is left, as its name does not say which title it is. When a version cannot be read, on
  either side, neither folder is changed and the log names the staged one. A folder of your own that
  only looks set aside is left: it must hold the same title at the version its name says. While the
  emulator or ES-DE runs, the swap waits for a later run, as items do, and the log says so. A folder
  that cannot be searched for such swaps, Cemu's game paths included, is named in the log.
- **A copy to another drive** into the library is written beside its destination as
  `.emukeep-<name>.partial`; one a killed run left is cleared when that item is next imported.
- **A copied download** is renamed `.emukeep-import-<name>` before it is removed, so what is left of
  it is never imported. A watch run removes what has that prefix at the top of each watch folder. A
  folder left with nothing else to import in it goes to the Trash, and the log
  asks to check that the game is in ES-DE, as its entry is written last. A download that cannot be removed
  (it holds a read-only folder) still counts as imported, and the log names what is left. One that
  cannot even be renamed (it is in a read-only folder) fails, with the library as it was and the
  download whole.

## --install-watch

Writes `emukeep-import.path` (a `PathChanged=` on each watch folder), `emukeep-import.service` (a
oneshot running `emukeep import`) and `emukeep-import.timer` (`OnBootSec=2min`,
`OnUnitInactiveSec=15min`, the fallback) into `~/.config/systemd/user/`, makes the watch folders,
reloads systemd and enables the path and the timer. Each unit starts with a line saying emukeep
wrote it; a unit of the same name without it is never replaced.

It refuses while emuscripts' `emu-import.path` or `emu-import.timer` are enabled, and names the
command that turns them off:

```
systemctl --user disable --now emu-import.path emu-import.timer
```

emukeep never touches a unit it did not write.

## Switch

`.nsp`, `.xci`, `.nsz` and `.xcz` files, loose or from an archive, are told apart by their title id:
the first run of exactly 16 hex digits starting `01` in the name, bracketed (`[0100…800]`) or not
(`Game 0100…800 v131072.xci`), the same as `launch` reads it, else the `.tik` name inside the NSP.
A last three digits of `000` is a base game, `800` an update, anything else DLC; a file with no
readable title id is a base game.

- A base game goes to ES-DE's `switch` folder. An update or DLC goes to the first
  `Paths\external_content_dirs\N\path` of Eden's `qt-config.ini` (`[UI]`), for the Eden install
  emukeep detects. emukeep reads that file and never writes it. With no external content folder
  every update and DLC fails with the reason (add one in Eden's Settings, General, External
  Content); base games still import.
- A truncated or invalid NSP (no `PFS0`, data past the end of the file, no `.nca` or `.ncz` in it)
  or XCI (no `HEAD` magic, valid size past the end) fails with that reason and goes to the failed
  folder.
- An update or DLC `.nsz` or `.xcz` stays compressed when the installed Eden reads them (from
  `0.2.2-rc0`; an Eden whose version cannot be read counts as not reading them). A base one stays
  compressed only when ES-DE's `switch` system (`custom_systems` over the shipped list) also lists
  the extension. A solid NCZ (not block-compressed) is always decompressed. Otherwise
  `nsz -D -o <scratch> --keys <Eden's keys folder> <file>` runs and the `.nsp` or `.xci` it makes is
  imported in its place. A missing `nsz`, a failing one or one that makes no `.nsp` or `.xci` fails
  the file, naming the tool; nothing half-written stays in the library.
- Only the newest update of a game is kept. A newer update replaces the one in the external content
  folder, which goes to the Trash; an older or equal one is already in the library. An update with
  no `[vNNN]` in its name, or beside an installed one with none, keeps both and warns in the log and
  the notification.
- A base game whose title id is in the ROM folder, or a DLC of the same title id and version in the
  external content folder, is already in the library. A base game with no title id is when a file of
  the same name and size is there; a different file of that name is placed with ` (2)` added.

```toml
[import.switch]
keep_old_updates = true     # keep every version of an update (default false)

[import.tools]
nsz = "/opt/nsz/nsz"        # absolute, or under ~/; default: nsz on PATH
```

An unknown key under either table, a `keep_old_updates` that is not true or false and a relative
`nsz` path are refused when the intent loads.

## PS3

PS3 games go through RPCS3, the AppImage in `~/Applications` or the Flatpak `net.rpcs3.RPCS3`, and
its `dev_hdd0` is the one RPCS3's `vfs.yml` names. Import looks for those two only: a `start` or
`process` that `emulators/rpcs3.toml` declares for `launch` and `apply` (a portable RPCS3
elsewhere) is not read here, so with one declared, import still installs into the AppImage's or
the Flatpak's `dev_hdd0`. While ES-DE or RPCS3 runs, or when RPCS3 is not found or cannot be read, PS3 items are left in the
watch folder for the next run and the log says why; other systems still import. Each item is imported whole or left as it
was, including when the run is interrupted.

- **Packages.** The `.rap` licences (16 bytes or more) and `.edat` files of the item are copied into
  `dev_hdd0/home/00000001/exdata/`, where RPCS3 reads them; a different file of the same name
  already there fails the package. The `.pkg` itself is then installed by
  `rpcs3 --headless --installpkg <package>`, handed to RPCS3 where it lies, never copied (on an
  exFAT SD card a copy would double the space and time), in its own process group, stopped with its
  group after an hour or on interruption. RPCS3's exit status says nothing (it aborts as it closes
  whether or not it installed), so the result is read from the disk: `game/<serial>/PARAM.SFO`
  written by the run, and `USRDIR/EBOOT.BIN` for a base game. A base game gets a serial file `<Title>.ps3` holding its
  serial (nine capital letters or digits, the `TITLE_ID` of its `PARAM.SFO`) and a game list entry with `RPCS3 Game Serial (Standalone)`; one with no licence is
  logged "no licence (.rap) was found", which a free game does not need. An update or DLC gets no
  entry and is logged with its version or content id. A PS4 package (`\x7FCNT`), a file that is no
  PS3 package or a truncated one fails without RPCS3. When nothing is on disk the item fails with
  RPCS3's last error and the path of its install log, and what the run wrote is taken back.
- **Licences alone.** A `.rap` of at least 16 bytes is copied into
  `dev_hdd0/home/00000001/exdata/`; a shorter one fails.
- **Game folders.** A folder with `PARAM.SFO` and `USRDIR/` is moved to `dev_hdd0/game/<serial>/`,
  with a serial file when it is a base game; a different folder already there fails, naming it. A
  disc folder (`PS3_GAME/PARAM.SFO`) is moved to `<Title>.ps3/` with `RPCS3 Directory (Standalone)`;
  one whose `EBOOT.BIN` is still encrypted fails.
- **Disc images.** A decrypted `.iso` is placed as `<Title>.iso` with `RPCS3 ISO (Standalone)` when
  the installed RPCS3 boots images (from `0.0.39-18648`), else extracted with `7z` into a
  `<Title>.ps3/` disc folder. An encrypted one takes the `.dkey` of its own name, else the only
  `.dkey` of the item. When RPCS3 boots encrypted images (from `0.0.40-19185`) the image is placed
  with its key beside it, renamed after it, and PS3Dec is not run; otherwise the user's PS3Dec
  (`PS3Dec d key <key> <image> <out>`) decrypts it in scratch first. No key, a key that is neither
  16 bytes nor 32 hex digits, or no PS3Dec fails; PS3Dec failing or leaving the image encrypted
  sends the image and its key to the failed folder with "decryption with <key> failed". An RPCS3
  whose version cannot be read, or that no range of its version table holds, counts as booting
  neither, and the log says why.

`<Title>` is the item's cleaned name for an item of one game, else the game's `TITLE` from
`PARAM.SFO`, with ` (2)`, ` (3)` added when the name is taken. A base game already installed with an
entry (a serial file holding its id, or a `.ps3` link to its folder) is already in the library; one
installed with no entry gets only the entry. A disc game is already in the library when an entry
has its serial. An entry of the `ps3` folder that is there but cannot be read fails the item rather
than risk listing the game twice, and an entry is written only with a command the `ps3` system has
(a `custom_systems/` one may lack it), else the item fails and is put back. Existing `.ps3` links
and the system's `<alternativeEmulator>` are never changed.
emukeep never downloads, bundles or links PS3Dec or `7z`.

## PS4

PS4 games go through shadPS4, the AppImage in `~/Applications` or the Flatpak
`net.shadps4.shadPS4`. Import reads its settings from its user dir (`$XDG_DATA_HOME/shadPS4`, else
`~/.local/share/shadPS4`; the Flatpak's is under `~/.var/app`): the enabled entries of
`General.install_dirs` and `General.addon_install_dir` of `config.json`, or, when there is no
`config.json`, `installDirs` and `addonInstallDir` of `config.toml`. emukeep reads these and never
writes them, and never writes ES-DE's `custom_systems` either. It takes extracted folders (a folder
holding `sce_sys/param.sfo`) and `.pkg` packages, loose or from an archive; what a folder is comes
from its `param.sfo`.

- **Packages.** A `.pkg` is extracted with `ps4-pkg-tool <package> <scratch>` into a hidden scratch
  folder beside it, in its own process group, stopped with its group after two hours or on
  interruption. The tool is the one `[import.tools] ps4-pkg-tool` names, else the one on `PATH`; it
  is never downloaded, bundled or linked. Before it runs, the scratch folder's filesystem must have
  1.1 times the package's size plus 1 GiB free, else the package fails saying so. The tool's exit
  is not trusted: a file with no PKG header exits 1 printing an empty `Failed to open PKG:`, and a
  truncated `\x7FCNT` package exits 0, prints `Extraction complete` and leaves a folder named with
  spaces. A package was extracted only when the tool exited 0 and exactly one folder holding
  `sce_sys/param.sfo` is left under the scratch folder; otherwise it fails with the tool's last
  line (or its exit code), and the scratch folder is removed. A file that starts `\x7FPKG` fails as
  a PS3 package, and any other file without `\x7FCNT` as no PS4 package. With the tool missing a
  package fails naming `ps4-pkg-tool`; extracted folders still import.
- **Games.** A folder with `CATEGORY gd` and an `eboot.bin` is moved to
  `<first enabled install dir>/<TITLE_ID>` and given a serial file `<Title>.ps4` holding the
  `TITLE_ID` in ES-DE's `ps4` folder and a game list entry whose `<altemulator>` is
  `shadPS4 Game Serial (Standalone)`. `<Title>` is the item's cleaned name for an item of one
  thing, else the game's `TITLE`, with ` (2)`, ` (3)` added when the name is taken.
- **Updates.** A `gp` folder is moved to `<TITLE_ID>-UPDATE` beside the installed game's folder,
  in whichever enabled install dir holds the game. Within an item, and across the items of a pass
  that are extracted folders, packages or folders holding only those, games are handled before
  updates (a package's category is read from the `param.sfo` in its entry table, without
  extracting it); archives keep name order across items, as they cannot be looked into unopened; an update whose game is not
  installed goes to the first enabled install dir and the log says its game is not installed. An
  update gets no entry.
- **DLC.** An `ac` folder is moved to `<addon dir>/<TITLE_ID>/<label>`, the label being
  `CONTENT_ID` from its 21st character on, else the folder's name.
- **Fails**, with the reason: a `param.sfo` that cannot be read or has no `TITLE_ID` (which must be
  letters and digits, as it names a folder), a `gd` folder with no `eboot.bin`, no `CATEGORY` or
  any category but `gd`, `gp` and `ac` (named in the reason).

**Already in the library.** A game whose `TITLE_ID` folder is in any enabled install dir and that
has an ES-DE entry (a serial file holding the id, or a `.ps4` link that resolves to the folder) is
already in the library; one installed with no entry gets only the entry. A game that is not
installed but has a serial file holding its id is installed without a second entry. A DLC whose
folder for the same `TITLE_ID` and label exists is already in the library. An update newer than the
installed one (`APP_VER`, compared as numbers part by part, so `01.10` is newer than `01.09`)
replaces it: the new one is brought beside the old, the old is renamed
`<TITLE_ID>-UPDATE (replaced <version>)` and sent to the Trash once the item is done (a run killed
in between is finished by the next one, see [After a killed run](#after-a-killed-run)); the same or an
older version is already in the library. An `APP_VER` that cannot be read on either side keeps the
installed update, fails the incoming one with the reason, and the log says why. An entry of the
`ps4` folder that is there but cannot be read fails the item rather than risk listing the game
twice, and an entry is written only with a command the `ps4` system has.

**Left in the watch folder.** No item is at fault when the machine cannot take PS4 items: they are
left whole, in the watch folder, and the log and `doctor` say why; the next run imports them once
that changes. That is when the `ps4` system ES-DE uses (`custom_systems` over the shipped list) has
no `shadPS4 Game Serial (Standalone)` command, when shadPS4 is not found or its settings cannot be
read or name no enabled install dir or no addon dir, when ES-DE has no `ps4` folder, and while ES-DE
or shadPS4 runs (the log names the program). Existing `.ps4` links and the system's
`<alternativeEmulator>` are never changed. Each item is imported whole or left as it was, including
when the run is interrupted: a moved folder is moved back, a written serial file and entry are
removed, a replaced update is put back, and the scratch folder is removed.

```toml
[import.tools]
ps4-pkg-tool = "/opt/ps4/ps4-pkg-tool"   # absolute, or under ~/; default: ps4-pkg-tool on PATH
```

emukeep never downloads, bundles or links `ps4-pkg-tool` or `7z`. It only extracts fake-signed
packages (fPKG); a retail package fails with the tool's own message.

## Wii U

Wii U downloads go through Cemu, the AppImage in `~/Applications`, the Flatpak `info.cemu.Cemu` or
`Cemu` on `PATH`. Import reads Cemu's `settings.xml` (`$XDG_CONFIG_HOME/Cemu`, else
`~/.config/Cemu`; the Flatpak's is under `~/.var/app`): `<mlc_path>` is the **MLC**, and Cemu's
default (`mlc01` of its data folder, `$XDG_DATA_HOME/Cemu` or `~/.local/share/Cemu`) when it is
empty; `<GamePaths>` are where Cemu looks for games, the first being where a NUS dump goes. emukeep
reads these and never writes them, and never writes ES-DE's `custom_systems` either. A `settings.xml`
that is not there is Cemu not yet run (its defaults); one that is there and cannot be read fails
the folders and dumps with that reason. A Cemu that is not found fails them too: image files import
without it.

- **Images.** A `.wua`, `.wud`, `.wux` or `.wuhb` is moved to ES-DE's `wiiu` folder. A file of the
  same name and size already there is already in the library; the same name with another size is
  placed with ` (2)`, ` (3)` added.
- **Decrypted folders.** A folder holding `code/app.xml` and `meta/meta.xml` is installed into the
  MLC at `usr/title/<first 8 hex>/<last 8 hex>`, in lower case as Cemu names them, with the title
  id and version of `app.xml` (`title_id` in hex, `title_version` in decimal). The type word of the
  id says what it is: `00050000` a base game, `0005000e` an update and `0005000c` DLC; any other
  fails naming the type. A base game or update whose `code/` has no `.rpx` fails as an encrypted or
  incomplete dump. A folder is found whatever the case of an existing folder of the MLC.
- **NUS dumps.** A folder holding `title.tmd` and `.app` files is encrypted and cannot live in the
  MLC: it is moved whole to Cemu's first game path, under its own name. Its title id is the
  big-endian `u64` at `0x18C` of `title.tmd` and its version the `u16` at `0x1DC`. A dump with no
  `title.tik` fails (Cemu cannot read it without), as does Cemu with no game path.
- **Base games get an entry.** A base game, from the MLC or a dump, is given `<Title>.wiiu` in
  ES-DE's `wiiu` folder holding its title id, and a game list entry naming the command
  `Cemu title id (emukeep)`, which starts it with `cemu -t`; the system's default command is left
  as it is, so images keep starting with it. `<Title>` is `longname_en` of
  `meta/meta.xml` (lines joined with a space, characters a file name cannot hold removed), else the
  cleaned name of the item, with ` (2)`, ` (3)` added when the name is taken. No entry is written
  when a `.wiiu` file there already holds the title id. ES-DE's own `wiiu` system does not list
  `.wiiu`, so the entry shows only under a custom system that does: [the example
  pair](examples/es-de/files/es_systems.xml) has one, placed with `[frontend.esde] place`
  ([launch](launch.md#es-de)). When the active `wiiu` system does not list `.wiiu`, or has no
  `Cemu title id (emukeep)` command, a base game fails whole, nothing installed, and the reason
  names what is missing and `~/ES-DE/custom_systems/es_systems.xml`; updates, DLC and images still
  import.

**Already in the library.** Updates, DLC and base games are judged by version against every
storage Cemu reads, since Cemu uses the highest version it finds: the MLC and each game path,
searched below for NUS dumps and decrypted folders. A title no newer than a copy in any of them is
already in the library, the log naming where it is installed. Otherwise it goes where it belongs
and a copy in another storage is left alone. Where it goes, the title installed there (in the MLC,
or a dump under the first game path; a dump replaces only a dump) is replaced by a newer version, the new folder
brought beside the old, the old renamed `<name> (replaced v<N>)` and sent to the Trash once
the item is done (for a dump, in the folder it was in); the same version is already in the library,
and so is an older one, the log saying `v<N> is installed`. Both send their source to the Trash.
Nothing is deleted. An installed title whose version cannot be read keeps it, and the incoming one
fails with the reason. A base game installed with no entry gets only the entry. Two versions of a
title in one item are judged one after the other, each from what the one before left on disk.

**Held.** While Cemu or ES-DE runs the items stay in the watch folder: replacing a title Cemu has
open would break it, and ES-DE writes its game lists when it quits, over the entry a base game is
given. A machine with no Cemu holds nothing.

Each item is imported whole or left as it was, including when the run is interrupted: a moved
folder is moved back, a written entry is removed, a replaced title is put back, and folders made
for the install are removed.

There is no `.wua` packing: Cemu reads a decrypted folder as it is, and ZArchive is not needed.

## Checks

`emukeep doctor` reports, for each watched system that has an importer, the watch folder (there and
writable, or makeable) and ES-DE's ROM folder (writable); a warning when `7z` or `notify-send` is
missing; and the systems with no importer yet. When `switch` is watched it also reports `nsz`
(ready, or a warning with the fix that says whether the installed Eden still needs it), Eden's
`keys/prod.keys` (a warning when absent) and Eden's external content folder (a warning when none is
set, it is not there or Eden is not found). That last check is a warning rather than missing
because it does not stop `import`: updates and DLC fail one by one, and base games and other
systems still go. When `ps3` is watched it reports RPCS3 and its version, RPCS3's `dev_hdd0` (there
and writable) and PS3Dec: not needed when RPCS3 boots encrypted images, ready when found, a warning
when it is missing and needed. Each is a warning rather than missing for the same reason: without
RPCS3 PS3 items wait, without its `dev_hdd0` each item installed there fails, and other systems
still go. When `ps4` is watched it reports shadPS4,
its install dirs and its addon dir (each set, there and writable), whether ES-DE's `ps4` system has
the `shadPS4 Game Serial (Standalone)` command (the check names
`~/ES-DE/custom_systems/es_systems.xml`, where a system is added) and `ps4-pkg-tool` (a warning
naming it when missing: packages fail and extracted folders still import). These are warnings too:
without one, PS4 items wait in their watch folder, and other systems still go. When `wiiu` is
watched it reports Cemu's MLC (there and writable: decrypted folders fail without it), Cemu's game
path (set, there and writable: NUS dumps fail without it) and whether ES-DE's `wiiu` system lists
`.wiiu` and has a `Cemu title id (emukeep)` command (base games fail without them, the check names
`~/ES-DE/custom_systems/es_systems.xml`). Each
is a warning, never missing: image files and every other system still import.
