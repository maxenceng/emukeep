# 12. RPCS3 and shadPS4 have adapters of their own

Status: accepted

## Context

RPCS3 and shadPS4 were handled by the generic file adapter: native entries in files the intent
declares, a content dir to copy files into, and no per-game entries. Both emulators have patches, and
what turns a patch on is not a file to copy:

- RPCS3 applies a patch when `patch_config.yml` holds `Enabled: true` for it, under the hash of the
  patch, its name, the game's title, the game's serial and the app version. The patch lives in
  `patch.yml` (downloaded, replaced at each download), `imported_patch.yml`, or
  `patches/<serial>_patch.yml`; RPCS3 reads no other file of the folder. One patch is listed under
  several hashes and versions for one serial, and a patch file is YAML with anchors, aliases and
  flow lists.
- shadPS4 (v0.21.0) loads a patch XML only through the `files.json` of its folder, a map from each
  file to the serials it is for, takes the first file listing the serial, and applies the
  `<Metadata>` whose `isEnabled` attribute is `true`. The XML shipped by the patch repository has
  no `isEnabled` at all.

A generic target cannot read either, and cannot refuse a name no patch file lists.

## Decision

- **RPCS3 and shadPS4 are named adapters.** PPSSPP and PrimeHack stay generic. The generic adapter's
  file, process and start handling moved into `Declared`, which the two new adapters and the generic
  one share, so an intent written for the generic adapter (`[paths]`, `[process]`, `content_dir`,
  `start`) still loads and applies. `[paths]` is now allowed beside a named adapter for these two
  (`TargetCatalog::declares_paths`), and `process` and `content_dir` are optional: the adapter finds
  the folders as `import` does (AppImage or Flatpak). A declared `content_dir` is RPCS3's `patches`
  folder (the config folder is its parent) and shadPS4's folder of patch folders.
- **A game is its serial**, refused at load for any other id with the form expected. For shadPS4 it is
  four capital letters and five digits (`CUSA00207`), the form of every PS4 `TITLE_ID`. For RPCS3 it
  is nine capital letters or digits (`BLES00001`, homebrew `NP0APOLLO`), the rule import already
  used, as RPCS3 installs and patches a homebrew game by it as well; `adapters::Serial` holds both
  forms (`SerialForm`), and PS3 import checks its ids with it rather than a rule of its own. Per-game entries are patches only; a native key
  under a game is refused. `enable` with no game is refused, as a patch is matched by serial.
- **The intent decides the whole set of a game that names patches**: those are on and the game's
  others are off; a game the intent does not name is untouched, and each `apply` restores the choice.
  For RPCS3 only the entries of that game's serial in `patch_config.yml` change, and an entry that
  is turned off keeps its `Configurable Values`; values are never set. For shadPS4 `isEnabled="true"`
  goes on the named `<Metadata>` and `isEnabled="false"` on the file's others, written literally as
  the ticket says, and nothing else in the XML changes. `isEnabled` is per file, and one file lists
  every serial of its `<TitleID>` (a game's regions): naming patches for one serial decides that file
  for every serial it lists, so for shadPS4 a game the intent does not name is untouched only when it
  shares no patch file with one it names. `apply` goes on and warns, once per file, naming the
  listed serials the intent names no patches for: a user usually owns one region, and refusing
  would make them name regions they do not have. Each name re-decides every file listed for the game from
  all the names turned on so far, so a file the same game places in the run is decided as well.
- **`apply` reads the patch files as the run will leave them.** A patch file placed by the same run
  is read from the run's staged text, not from disk (an adapter says so with `Adapter::stages_placed_file`, and then the file is staged with the run's others and saved with them), so it can be enabled at once.
- **RPCS3 places only `<serial>_patch.yml`.** `patch.yml` and `imported_patch.yml` are refused as
  RPCS3's own, any other name as one RPCS3 never applies. An unreadable patch file is refused naming
  file and line, never skipped. A name no file lists for the game is refused naming the game. A
  `patch_config.yml` saved as `{}` (yaml-cpp's empty map, written when no patch is on) is edited as
  an empty file and replaced.
- **shadPS4 places `<folder>/<file>.xml`** under its patches folder and records the file in that
  folder's `files.json` with the `<TitleID>` serials, keeping the other entries and creating the
  index when it is missing (**patch index** in the glossary). A name missing from the game's file, a
  name found in more than one patch folder, a serial two files of one index list, and two games
  that share an XML while the intent enables different sets are refused.
- **A YAML reading mode.** The YAML codec stays an editor that refuses flow lists, anchors and
  aliases it cannot edit byte for byte. A second parser mode reads them (`read_yaml`) so patch files
  can be read; it never edits.
- **Reading mode still refuses** flow mappings with entries, tags and several documents. A repeated key is
  kept, as RPCS3's patch file repeats `Anchors:`. `read_yaml` can skip the values under named keys, so a
  reader of a few keys of a megabytes-long file does not hold the rest.
- **A declared `start` wins over the install found.** The install is then the declared one: its kind says
  what is started, not where the patches were found.
- **No probing.** `check-update` and `update` stay refused for both, `prune` skips both, and
  `doctor` leaves them out of the update checks (`Adapter::can_probe`). The loader refuses an
  `[update.<emulator>]` channel for them through `TargetCatalog::probes`, its own question, not
  through `declares_paths`, so built-in files and a probe can each come later on their own.
- **The process the intent declares counts as the emulator running, beside the ones the adapter knows,** as
  a portable build has a name of its own (`is_running` in `adapters/rpcs3/adapter.rs` and
  `adapters/shadps4/adapter.rs`).

## Consequences

Patches for both emulators are reproducible from the intent. The two adapters know two formats that
upstream may change; the shipped excerpts under `tests/fixtures/homes/rpcs3-patches` and
`shadps4-patches` are the tests of what they read. shadPS4 never ships `isEnabled`, so a patch is
off until the intent names it, and a patch file a user edited by hand has its `isEnabled` values
rewritten on the next `apply` of a game that names patches.
