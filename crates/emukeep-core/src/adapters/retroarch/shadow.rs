//! The files of other games and folders that keep a core-wide options or remaps entry from
//! applying.
//!
//! RetroArch reads a game's or a folder's file instead of the core's, so for that game the key has
//! the value that file holds, or the core's default when it holds none, whatever the core's file
//! says. emukeep writes only the files the intent names, and says which others stand in the way,
//! on every run: the one that wrote the core's file and each one after it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::kv;
use super::names::Named;
use super::refuse::{self, Level};
use crate::adapters::Run;
use crate::intent::NativeEntry;

/// A global entry on a core's or a folder's options or remaps, and where that file is.
pub(super) struct Placed<'a> {
    pub named: Named,
    pub path: PathBuf,
    pub entry: &'a NativeEntry,
}

/// One warning for each file the intent does not name that leaves a core-wide entry of `placed`
/// without effect. `config` is the `retroarch.cfg` the run leaves: files it makes RetroArch
/// ignore stand in no one's way.
pub(super) fn warnings(config: &str, placed: &[Placed<'_>], run: &Run<'_>) -> Vec<String> {
    let mut core_wide: BTreeMap<&Path, Vec<&Placed<'_>>> = BTreeMap::new();
    for entry in placed.iter().filter(|p| p.named.folder.is_none()) {
        if refuse::ignored(config, entry.named.kind, Level::Narrower).is_none() {
            core_wide.entry(&entry.path).or_default().push(entry);
        }
    }
    let named: Vec<&Path> = placed
        .iter()
        .map(|p| p.path.as_path())
        .chain(
            run.games
                .iter()
                .flat_map(|(_, files)| files.settings.iter().map(|file| file.path.as_path())),
        )
        .collect();
    let mut warnings = Vec::new();
    for (path, entries) in core_wide {
        let wanted = kv::pairs(&run.text(path));
        for other in files_like(path, &named) {
            let held = match fs::read(&other) {
                Ok(bytes) => kv::pairs(&String::from_utf8_lossy(&bytes)),
                Err(err) => {
                    warnings.push(format!(
                        "{} could not be read ({err}): RetroArch reads it instead of {} for its \
                         game or folder, so the intent's entries may not apply there",
                        other.display(),
                        entries[0].named
                    ));
                    continue;
                }
            };
            let kept: Vec<&str> = entries
                .iter()
                .map(|p| p.entry.key.key.as_str())
                .filter(|key| held.get(*key) != wanted.get(*key))
                .collect();
            if !kept.is_empty() {
                warnings.push(format!(
                    "{} keeps {} of {} from applying: RetroArch reads that file instead for its \
                     game or folder; name it in the intent, or change it by hand",
                    other.display(),
                    kept.join(", "),
                    entries[0].named
                ));
            }
        }
    }
    warnings
}

/// The files beside `own` with its extension, in name order, that the intent does not name.
fn files_like(own: &Path, named: &[&Path]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = own
        .parent()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension() == own.extension())
        .filter(|path| !named.contains(&path.as_path()))
        .collect();
    found.sort();
    found
}
