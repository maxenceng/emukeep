# 9. The PS4 importer judges its tool by the disk, holds what the machine cannot take, and replaces an update through the Trash

Status: accepted

## Context

The PS4 importer (#62) extracts `.pkg` files with the user's `ps4-pkg-tool` and places games,
updates and DLC where shadPS4's settings say. No real fake-signed package was available to read the
tool's output layout from, so only two failures were observed on the installed tool: a file with no
PKG header exits 1 printing an empty `Failed to open PKG:`, and a truncated `\x7FCNT` package exits
0, prints `Extraction complete` and leaves a folder named with spaces.

An update is installed as `<TITLE_ID>-UPDATE`, so a newer one has the same name as the one it
replaces, and the pass sends to the Trash only what an importer names as `Superseded`, after the
importer has returned.

## Decision

- **A package was extracted only when the tool exited 0 and exactly one folder holding
  `sce_sys/param.sfo` is left** under its scratch folder (the folder itself counts, and the search
  goes four levels down). A zero exit alone is not enough (the truncated package), and a folder on
  disk with a non-zero exit is not trusted either: a tool that failed part-way may have written
  `param.sfo` first. The reason is the tool's last line of output or complaint, else its exit code.
- **Machine-level preconditions leave the items in the watch folder; they do not fail them.** No
  `shadPS4 Game Serial` command in ES-DE's `ps4` system, no shadPS4, settings that cannot be read
  or name no enabled install dir or no addon dir, no ES-DE `ps4` folder, and ES-DE or shadPS4
  running all hold every PS4 item for the next run: no item is at fault, and a failed item goes to
  the failed folder where the user would have to put it back. The PS3 importer, built earlier,
  failed each item when RPCS3 was missing; the same reasoning holds there, so it now holds its
  items too when RPCS3 is not found or cannot be read. A missing `dev_hdd0` still fails only the
  PS3 items installed into it, as disc folders and images do not need it.
- **The doctor's PS4 checks are warnings,** for the same reason the PS3 ones are: a `missing` check
  stops `import` for every system, and here only PS4 items wait.
- **shadPS4's settings are read from `config.json`, else `config.toml`,** by the adapter, which
  never writes them. A file that exists and cannot be read or parsed is the reason items are held,
  not an empty list.
- **A newer update replaces the installed one through a rename, not a deletion.** The new folder is
  brought beside the old (a copy when the library is on another drive), the old is renamed
  `<TITLE_ID>-UPDATE (replaced <version>)` and the new one renamed into place (both on one drive),
  and the old one is returned as `Superseded`, so the pass trashes it once the item is done. An
  interruption the run sees puts the old one back and trashes nothing. A killed run can leave the
  title between the two renames; the next `import` finishes the swap before any item, so no
  interruption leaves an install with no update for longer than until that run. The swap and its
  recovery are shared with the Wii U importer (`import/swap`), which supplies only where updates
  are and how a version is read.
- **A staged update needs no completeness check,** as `.<name>.emukeep-new` only appears through a
  rename, on one drive or after a whole copy. Rejected: taking only a free name beside a leftover
  (it leaves full-size hidden copies and titles with no update), sending every leftover to the
  Trash (the same gap), and `RENAME_EXCHANGE` (it needs a fallback where the file system lacks it,
  and does not help with what is already left).
- **An importer says in what order its items go** (`Importer::order`), so that an item holding
  only updates goes after the games, whatever their names, in a watched folder and on the command
  line. An extracted folder's category is read from its `param.sfo`; a package's from the
  `param.sfo` in its entry table, without extracting it, as shadPS4's own reader did before it
  dropped packages (the entry count at `0x10`, the table's offset at `0x18`, entry `0x1000`, stored
  as it is). That layout was read from shadPS4's source, not from a real package; a package whose
  category cannot be read keeps its place by name, which costs a false "not installed" line at
  worst. An archive cannot be looked into before it is extracted and keeps name order across items;
  within one item the importer opens every package and extracted folder and places the updates
  last.
- **`TITLE_ID` must be letters and digits,** as it becomes a folder name inside the user's install
  dirs; a `param.sfo` is not trusted to hold no path.
- **The free space is asked of the filesystem by the command that composes the importer**
  (`Options::free_space`), as `import` may not name `update`, where the function lives.
- **`ps4-pkg-tool` gets a long time limit for one package,** as a 50 GB game takes minutes
  (`import/ps4/mod.rs` `Options::extraction`).

## Consequences

A tool that exits 0 and writes the folder late, or one that prints its result as it goes, changes
nothing. A package the tool extracts into two folders holding a `param.sfo` (a game with its DLC in
one package) fails, and its reason says how many were found. An update whose game is installed in
no enabled dir goes to the first one, and the next run that brings the game finds the update beside
it only when the game goes to the same dir.
