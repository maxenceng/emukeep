//! The files of other games and folders that matter to a run: those that keep a core-wide options
//! or remaps entry from applying, and those a game's new file may hide.
//!
//! RetroArch reads a game's or a folder's file instead of the core's, so for that game the key has
//! the value that file holds, or the core's default when it holds none, whatever the core's file
//! says. Overrides stack instead: a narrower `.cfg` stands in the way only of the keys it holds.
//! emukeep writes only the files the intent names, and says which others stand in the way,
//! on every run: the one that wrote the core's file and each one after it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::kv;
use super::names::{Kind, Named};
use super::refuse::{self, Configs, Level};
use crate::adapters::Run;
use crate::intent::NativeEntry;

/// A global entry on a core's or a folder's file, and where that file is.
pub(super) struct Placed<'a> {
    pub named: Named,
    pub path: PathBuf,
    pub entry: &'a NativeEntry,
}

/// One warning for each file the intent does not name that leaves a core-wide entry of `placed`
/// without effect. `config` is the config folder and `main` the `retroarch.cfg` the run leaves: files
/// RetroArch ignores stand in no one's way.
pub(super) fn warnings(
    config: &Path,
    main: &str,
    placed: &[Placed<'_>],
    run: &Run<'_>,
) -> Vec<String> {
    let mut core_wide: BTreeMap<&Path, Vec<&Placed<'_>>> = BTreeMap::new();
    for entry in placed.iter().filter(|p| p.named.folder.is_none()) {
        core_wide.entry(&entry.path).or_default().push(entry);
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
        let Named { core, kind, .. } = &entries[0].named;
        let stacks = *kind == Kind::Cfg;
        let reads = if stacks { "over" } else { "instead of" };
        for other in files_like(path, &named) {
            let stem = other.file_stem().and_then(|stem| stem.to_str());
            let configs = Configs::of(config, core, stem, main.to_owned(), |path| run.text(path));
            if refuse::ignored(&configs, *kind, Level::Narrower).is_some() {
                continue;
            }
            let held = match fs::read(&other) {
                Ok(bytes) => kv::pairs(&String::from_utf8_lossy(&bytes)),
                Err(err) => {
                    warnings.push(format!(
                        "{} could not be read ({err}): RetroArch reads it {reads} {} for its \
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
                .filter(|key| !stacks || held.contains_key(*key))
                .collect();
            if !kept.is_empty() {
                warnings.push(format!(
                    "{} keeps {} of {core} from applying: RetroArch reads that file {reads} {core} \
                     for its game or folder; name it in the intent, or change it by hand",
                    other.display(),
                    kept.join(", "),
                    core = entries[0].named
                ));
            }
        }
    }
    warnings
}

/// One warning for each options or remaps file the run makes for a game when the core has files
/// that may be the game's folder's. RetroArch reads the folder's until the game has its own, but
/// the intent does not say which folder a game is in, so the new file is a copy of the core's and
/// what only the folder's holds would be lost without a word.
pub(super) fn copied(run: &Run<'_>) -> Vec<String> {
    let files = || run.games.iter().flat_map(|(_, files)| &files.settings);
    let games: Vec<&Path> = files().map(|file| file.path.as_path()).collect();
    files()
        .filter(|file| file.path.extension().is_some_and(|ext| ext != "cfg"))
        .filter(|file| !file.path.exists())
        .filter_map(|file| {
            let core = file.path.parent()?.file_name()?;
            let others: Vec<String> = files_like(&file.path, &games)
                .iter()
                .filter(|other| other.file_stem() != Some(core))
                .filter_map(|other| Some(other.file_name()?.to_str()?.to_owned()))
                .collect();
            (!others.is_empty()).then(|| {
                format!(
                    "{} is new and starts as a copy of the core's file: if one of {} beside it is \
                     named after the folder the game is in, RetroArch read that one for the game \
                     until now, so copy over the settings you want to keep from it",
                    file.path.display(),
                    others.join(", ")
                )
            })
        })
        .collect()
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
