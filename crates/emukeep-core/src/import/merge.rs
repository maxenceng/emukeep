//! The plan of one set's merge: every change to disk, as steps that can be undone.
//!
//! A set `Game` becomes the folder `Game.m3u/` holding its discs and the playlist `Game.m3u`,
//! which lists them relatively in disc order. The first disc's game in `gamelist.xml` becomes the
//! folder's, its media take the folder's name (`Game.m3u.png`), and RetroArch's saves are renamed
//! to the playlist's.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::entries;
use super::media;
use super::saves;
use super::set::DiscSet;
use super::steps::Step;

/// A system's folders and its game list as it is now.
pub(super) struct Place<'a> {
    pub folder: &'a Path,
    pub media: &'a Path,
    /// The game list's path and text, when the system has one.
    pub gamelist: Option<(&'a Path, &'a str)>,
}

/// What a set's merge does.
#[derive(Debug)]
pub(super) struct Plan {
    pub steps: Vec<Step>,
    pub notes: Vec<String>,
    /// The game list after the merge, when it changes.
    pub gamelist: Option<String>,
    /// Whether the set's folder was already there and discs are added to it.
    pub extends: bool,
}

/// The set's folder name: `Game.m3u`.
pub(super) fn folder_name(set: &DiscSet) -> String {
    format!("{}.m3u", set.name())
}

impl DiscSet {
    /// The plan of the set's merge, moving what is not in its folder yet; the reason it cannot be
    /// merged when it cannot.
    pub(super) fn plan(
        &self,
        place: &Place<'_>,
        saves: Option<&saves::Source<'_>>,
    ) -> Result<Plan, String> {
        let set = self;
        if set.is_merged() {
            return Err("every disc is in its folder already".to_owned());
        }
        let folder_name = folder_name(set);
        let target = place.folder.join(&folder_name);
        let extends = target.is_dir();
        if target.symlink_metadata().is_ok() && !extends {
            return Err(format!("{folder_name} is already a file in the folder"));
        }
        let mut steps = Vec::new();
        if !extends {
            steps.push(Step::MakeDir(target.clone()));
        }
        let mut moved: BTreeSet<String> = BTreeSet::new();
        for disc in set.discs() {
            for file in disc.files() {
                if set.inside().contains(file) {
                    continue;
                }
                if target.join(file).symlink_metadata().is_ok() {
                    return Err(format!("{folder_name}/ already holds {file}"));
                }
                if !place.folder.join(file).is_file() {
                    return Err(format!("{file} is not in the folder"));
                }
                steps.push(Step::Move {
                    from: place.folder.join(file),
                    to: target.join(file),
                });
                moved.insert(file.to_owned());
            }
        }
        steps.push(playlist(&target, set)?);

        let mut notes = Vec::new();
        let first = set.first();
        let mut new_gamelist = None;
        if let Some((path, text)) = place.gamelist
            && let Some(edited) = entries::merged(text, &folder_name, &first.file, &moved)
                .map_err(|why| format!("{} cannot be edited: {why}", path.display()))?
        {
            steps.push(Step::Replace {
                path: path.to_owned(),
                bytes: edited.clone().into_bytes(),
                original: text.as_bytes().to_vec(),
            });
            new_gamelist = Some(edited);
        }
        if moved.contains(&first.file) {
            let renames = media::rename(place.media, &first.stem(), &folder_name, &|_| false);
            steps.extend(renames.steps);
            notes.extend(renames.conflicts);
        }
        if let Some(source) = saves {
            let renames = source.renames(set, place.folder, &target);
            steps.extend(renames.steps);
            notes.extend(renames.notes);
        }
        Ok(Plan {
            steps,
            notes,
            gamelist: new_gamelist,
            extends,
        })
    }
}

/// The step that writes the playlist: the discs' files in order, one per line, relative.
fn playlist(target: &Path, set: &DiscSet) -> Result<Step, String> {
    let path: PathBuf = target.join(folder_name(set));
    let mut text = String::new();
    for disc in set.discs() {
        text.push_str(&disc.file);
        text.push('\n');
    }
    match fs::read(&path) {
        Ok(original) => Ok(Step::Replace {
            path,
            bytes: text.into_bytes(),
            original,
        }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Step::Create {
            path,
            bytes: text.into_bytes(),
        }),
        Err(err) => Err(format!("{} cannot be read: {err}", path.display())),
    }
}
