# RPCS3 and shadPS4: folders and patch files

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed.

A fact here was not checked again against upstream unless it says so. Paths in `code` are relative
to `crates/emukeep-core/src/`. [ADR 12](../adr/0012-rpcs3-and-shadps4-have-adapters-of-their-own.md)
says how the adapters use these files.

## RPCS3: folders

- Config: `$XDG_CONFIG_HOME/rpcs3` when that is absolute, else `~/.config/rpcs3` (`vfs.yml`,
  `config.yml`, `games.yml`, `patch_config.yml`). Log: `$XDG_CACHE_HOME/rpcs3/RPCS3.log`, else
  `~/.cache/rpcs3/RPCS3.log` (`fs::get_config_dir`, `fs::get_cache_dir`). The Flatpak has its own
  under `~/.var/app`. Each start rewrites the log.
- `vfs.yml` maps `/dev_hdd0/`. Missing, it is `$(EmulatorDir)dev_hdd0/`. `$(EmulatorDir)` is the
  folder the file names for it, else the config folder.
- `rpcs3 --version` prints `RPCS3 0.0.42-19759-ffc50905 Alpha`, in 0.3 s to 0.7 s on the author's
  machine. The first line of the log is `RPCS3 v0.0.42-19759-ffc50905 Alpha | master`.

## RPCS3: patch files

- The patch files are in `patches/` of the config folder, read in the order `patch.yml` (downloaded),
  `imported_patch.yml` (written on import), `<serial>_patch.yml` (the user's).
- Each maps a patch's hash (`PPU-…`, `SPU-…`, `PRX-…`, `OVL-…`) to its patches by name. A patch's
  `Games:` maps title to serial to app versions (`bin_patch`). `Anchors:` holds repeated text
  (`adapters/rpcs3/patch_file.rs`).
- `patch_config.yml` is hash, patch name, game title, serial, app version, `Enabled: true`. RPCS3
  also reads a bare boolean where the `Enabled:` map goes, its older form, as yaml-cpp reads a
  boolean. Boot never rewrites the file (`adapters/rpcs3/patch_config.rs`).
- A patch that was never turned on has no entry in `patch_config.yml`, and emukeep writes none to say it is
  off.

## shadPS4: folders and settings

- User dir: `$XDG_DATA_HOME/shadPS4` when that is absolute, else `~/.local/share/shadPS4`. The
  Flatpak has its own under `~/.var/app`.
- `config.json` holds `General.install_dirs` and `General.addon_install_dir`. An item of
  `install_dirs` is `{enabled, path}` or a plain path, which is enabled.
- An install that has not migrated has only `config.toml`: `installDirs` (paths, or `{path,
  enabled}` tables, with an optional parallel `installDirsEnabled`) and `addonInstallDir`, in
  `[General]` or at the top. emukeep reads it only when there is no `config.json`
  (`adapters/shadps4/mod.rs`).

## shadPS4: patch files

- A patch file is `<user dir>/patches/<folder>/<file>.xml`, loaded only through that folder's
  `files.json`, such as `{"Bloodborne.xml": ["CUSA00207", "CUSA03173"]}`.
- The index is read as a map, so "the first file listing the serial" is the first in the order of the
  file names (`adapters/shadps4/index.rs`).
- `<Patch>` holds a `<TitleID>` list of serials and one `<Metadata Name=...>` per patch, applied only
  with `isEnabled="true"`. The shipped files spread the attributes over several lines, with tabs and
  trailing spaces.
