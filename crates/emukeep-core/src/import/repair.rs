//! What an earlier tool left that `merge-discs` puts right, every run.
//!
//! `m3u_merge.py` named a merged game's media `Game.png` where ES-DE looks for `Game.m3u.png`, and
//! merged systems whose ES-DE list has no `.m3u` (3do, neogeocd), where `Game.m3u/` is a plain
//! folder and its playlist launches nothing.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::entries;
use super::media;
use super::merge::Place;
use super::report::{Kind, Outcome};
use super::scan::{self, Listing};
use super::set::stem_of;
use super::steps::Step;

/// One repair: its steps and the list as they leave it.
pub(super) struct Repair {
    pub outcome: Outcome,
    pub steps: Vec<Step>,
    pub gamelist: Option<String>,
}

/// The `Game` of each `Game.m3u` folder of the listing.
pub(super) fn set_folders(listing: &Listing) -> impl Iterator<Item = &str> {
    listing
        .dirs
        .iter()
        .filter_map(|dir| dir.strip_suffix(".m3u"))
        .filter(|name| !name.is_empty())
}

/// The media named `Game.<ext>` beside a `Game.m3u/` folder, renamed `Game.m3u.<ext>`. A pair of
/// both is reported and neither is touched. A game of the folder with the stem `Game` owns that
/// media, and it is left.
pub(super) fn media(place: &Place<'_>, listing: &Listing) -> Vec<Repair> {
    let mut repairs = Vec::new();
    for name in set_folders(listing) {
        if listing.files.iter().any(|file| stem_of(file) == name) {
            continue;
        }
        let renames = media::rename(place.media, name, &format!("{name}.m3u"), &|rest| {
            rest.starts_with(".m3u.")
        });
        if renames.steps.is_empty() && renames.conflicts.is_empty() {
            continue;
        }
        let kind = if renames.steps.is_empty() {
            Kind::Warning
        } else {
            Kind::Repaired
        };
        let mut outcome = Outcome::new(kind, format!("the media of {name}.m3u"));
        outcome.notes = renames.conflicts;
        repairs.push(Repair {
            outcome,
            steps: renames.steps,
            gamelist: None,
        });
    }
    repairs
}

/// The `Game.m3u/` folder `name` of a system whose list has no `.m3u`, split: the discs back in the
/// system's folder, the playlist deleted, the folder removed, and the game and media back to disc 1.
/// `None` for a folder this tool did not make. Planned from the game list as `place` holds it now,
/// so each split is planned after the one before it is done.
pub(super) fn split(place: &Place<'_>, name: &str) -> Option<Repair> {
    let gamelist = place.gamelist.map(|(_, text)| text);
    let title = format!("{name}.m3u");
    let folder = place.folder.join(&title);
    let inside = Listing::of(&folder).ok()?;
    // Not a folder this tool made when it has no playlist to go by.
    let listed = scan::playlist(&folder, name).ok()?;
    let skip = |why: String| {
        Some(Repair {
            outcome: Outcome::new(Kind::Skipped, format!("splitting {title}")).note(why),
            steps: Vec::new(),
            gamelist: None,
        })
    };
    let first = listed.first()?;
    let mut files: Vec<String> = Vec::new();
    let mut problem = None;
    for file in &listed {
        files.push(file.clone());
        if super::sheets::is_sheet(file) {
            match scan::sheet_tracks(&folder, file, &inside) {
                Ok(tracks) => files.extend(tracks),
                Err(why) => problem = Some(why),
            }
        }
        if !inside.files.contains(file) {
            problem = Some(format!(
                "the playlist lists {file}, which is not in the folder"
            ));
        }
    }
    if let Some(why) = problem {
        return skip(why);
    }
    if let Some(taken) = files
        .iter()
        .find(|file| place.folder.join(file).symlink_metadata().is_ok())
    {
        return skip(format!("{taken} is already in the system's folder"));
    }
    let mut steps: Vec<Step> = files
        .iter()
        .map(|file| Step::Move {
            from: folder.join(file),
            to: place.folder.join(file),
        })
        .collect();
    let playlist = folder.join(&title);
    let original = fs::read(&playlist).ok()?;
    steps.push(Step::Delete {
        path: playlist,
        original,
    });
    let moved: BTreeSet<&str> = files
        .iter()
        .map(String::as_str)
        .chain([title.as_str()])
        .collect();
    let left: Vec<&String> = inside
        .files
        .iter()
        .chain(&inside.dirs)
        .filter(|entry| !moved.contains(entry.as_str()))
        .collect();
    let mut outcome = Outcome::new(Kind::Repaired, format!("{title} split back into discs"));
    if left.is_empty() {
        steps.push(Step::RemoveDir(folder));
    } else {
        outcome.notes.push(format!(
            "{title}/ keeps {} file(s) the playlist does not list, so the folder stays",
            left.len()
        ));
    }
    let mut new_gamelist = None;
    if let Some(text) = gamelist {
        match entries::split(text, &title, first) {
            Ok(Some(edited)) => {
                if let Some((path, _)) = place.gamelist {
                    steps.push(Step::Replace {
                        path: path.to_owned(),
                        bytes: edited.clone().into_bytes(),
                        original: text.as_bytes().to_vec(),
                    });
                    new_gamelist = Some(edited);
                }
            }
            Ok(None) => {}
            Err(why) => {
                return skip(format!("the game list cannot be edited: {why}"));
            }
        }
    }
    steps.extend(media_back(place.media, name, &stem_of(first), &mut outcome));
    Some(Repair {
        outcome,
        steps,
        gamelist: new_gamelist,
    })
}

/// The media of the folder game back to disc 1's name: `Game.m3u.<ext>`, else the `Game.<ext>`
/// the old tool left.
fn media_back(media_dir: &Path, name: &str, first_stem: &str, outcome: &mut Outcome) -> Vec<Step> {
    let mut moved = media::rename(media_dir, &format!("{name}.m3u"), first_stem, &|_| false);
    let planned: BTreeSet<_> = moved
        .steps
        .iter()
        .filter_map(|step| match step {
            Step::Move { to, .. } => Some(to.clone()),
            _ => None,
        })
        .collect();
    let old = media::rename(media_dir, name, first_stem, &|rest| {
        rest.starts_with(".m3u.")
    });
    moved.steps.extend(
        old.steps
            .into_iter()
            .filter(|step| !matches!(step, Step::Move { to, .. } if planned.contains(to))),
    );
    outcome.notes.extend(moved.conflicts);
    outcome.notes.extend(old.conflicts);
    moved.steps
}
