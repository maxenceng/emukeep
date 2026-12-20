//! A core's options or remaps the run changes, and the files of other games and folders that
//! hold the same keys.
//!
//! RetroArch reads a game's or a folder's file instead of the core's, so a key that file holds
//! keeps its own value whatever the core's file says now. emukeep writes only the files the
//! intent names, and says which others stand in the way.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::checks::classify;
use super::kv;
use super::names::Kind;
use super::refuse::Level;
use crate::adapters::Run;

/// One warning for each file, not staged in the run, that holds a key a core-wide file of the run
/// changes.
pub(super) fn warnings(cfg: &Path, run: &Run<'_>) -> Vec<String> {
    let staged: Vec<&Path> = run
        .own
        .iter()
        .map(|file| file.path.as_path())
        .chain(
            run.games
                .iter()
                .flat_map(|(_, files)| files.settings.iter().map(|file| file.path.as_path())),
        )
        .collect();
    let mut warnings = Vec::new();
    for file in run.own.iter().filter(|file| file.path != cfg) {
        let Some((kind, Level::Core, label)) = classify(&file.path) else {
            continue;
        };
        if kind == Kind::Cfg {
            continue;
        }
        let changed = changed_keys(&file.original, file.codec.render());
        let Some(dir) = file.path.parent() else {
            continue;
        };
        for other in files_like(dir, &file.path, &staged) {
            let held = kv::pairs(&fs::read_to_string(&other).unwrap_or_default());
            let shadowing: Vec<&String> = changed
                .iter()
                .filter(|key| held.contains_key(*key))
                .collect();
            if shadowing.is_empty() {
                continue;
            }
            let keys: Vec<&str> = shadowing.iter().map(|key| key.as_str()).collect();
            warnings.push(format!(
                "{} holds {}, which {label} sets for the whole core: RetroArch reads {} for its \
                 game or folder instead, so it keeps its own value; name it in the intent, or \
                 change it by hand",
                other.display(),
                keys.join(", "),
                other.file_name().and_then(|n| n.to_str()).unwrap_or("it"),
            ));
        }
    }
    warnings
}

/// The keys whose value differs between two texts, or that one holds and the other does not.
fn changed_keys(before: &str, after: &str) -> BTreeSet<String> {
    let (before, after) = (kv::pairs(before), kv::pairs(after));
    before
        .keys()
        .chain(after.keys())
        .filter(|key| before.get(*key) != after.get(*key))
        .cloned()
        .collect()
}

/// The files beside `own` with its extension, in name order, that the run does not stage.
fn files_like(dir: &Path, own: &Path, staged: &[&Path]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension() == own.extension() && path != own)
        .filter(|path| !staged.contains(&path.as_path()))
        .collect();
    found.sort();
    found
}
