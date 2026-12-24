//! Updates and DLC: into the first external content folder of Eden, as the newest update of their
//! game, or as the one version of a DLC.

use std::path::PathBuf;

use super::library::{Held, scan};
use super::place::{Moved, free_name, move_file};
use super::title::{ContentType, TitleId, version_in};
use super::{Facts, Job};
use crate::import::pass::Found;

/// What an incoming update or DLC means for the content folder.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Already there, as this file.
    Already(String),
    /// To be placed; `superseded` are the installed files it replaces, `warning` what is worth
    /// saying about it.
    Place {
        superseded: Vec<PathBuf>,
        warning: Option<String>,
    },
}

/// Judges an incoming file against the files of its title that the folder holds.
pub(super) fn judge(
    content: ContentType,
    version: Option<u64>,
    name: &str,
    same_title: &[Held],
    keep_old_updates: bool,
) -> Verdict {
    let already =
        |held: &Held| Verdict::Already(format!("{name} (already in the library as {})", held.name));
    if content == ContentType::Dlc {
        return same_title
            .iter()
            .find(|held| held.version == version)
            .map_or(
                Verdict::Place {
                    superseded: Vec::new(),
                    warning: None,
                },
                already,
            );
    }
    // An update.
    if let Some(version) = version
        && let Some(held) = same_title.iter().find(|held| held.version == Some(version))
    {
        return already(held);
    }
    if keep_old_updates {
        return Verdict::Place {
            superseded: Vec::new(),
            warning: None,
        };
    }
    let Some(version) = version else {
        let warning = (!same_title.is_empty()).then(|| {
            format!("{name} has no version in its name: it and the installed update are both kept")
        });
        return Verdict::Place {
            superseded: Vec::new(),
            warning,
        };
    };
    if let Some(newer) = same_title
        .iter()
        .find(|held| held.version.is_some_and(|installed| installed >= version))
    {
        return already(newer);
    }
    let superseded = same_title
        .iter()
        .filter(|held| held.version.is_some())
        .map(|held| held.path.clone())
        .collect();
    let unreadable: Vec<&str> = same_title
        .iter()
        .filter(|held| held.version.is_none())
        .map(|held| held.name.as_str())
        .collect();
    let warning = (!unreadable.is_empty()).then(|| {
        format!(
            "{} has no version in its name: it is kept beside {name}",
            unreadable.join(", ")
        )
    });
    Verdict::Place {
        superseded,
        warning,
    }
}

impl Job<'_> {
    /// An update or DLC: into Eden's first external content folder.
    pub(super) fn content(
        &self,
        name: &str,
        content: ContentType,
        title: &TitleId,
        facts: &Facts,
    ) -> Vec<Found> {
        let folder = match self.content_folder(facts) {
            Ok(folder) => folder,
            Err(why) => return self.fail(why),
        };
        let version = version_in(name);
        let same_title: Vec<Held> = scan(&folder)
            .into_iter()
            .filter(|held| held.title.as_ref() == Some(title))
            .collect();
        let (superseded, warning) = match judge(
            content,
            version,
            name,
            &same_title,
            self.importer.options.keep_old_updates,
        ) {
            Verdict::Already(what) => return vec![Found::AlreadyInLibrary(what)],
            Verdict::Place {
                superseded,
                warning,
            } => (superseded, warning),
        };
        let placed = free_name(&folder, name);
        let kind = if content == ContentType::Update {
            "update"
        } else {
            "DLC"
        };
        match move_file(self.path, &folder.join(&placed), self.interrupted) {
            Moved::Done => {
                let mut found = vec![Found::Imported(format!(
                    "imported {name} ({kind}) to {}",
                    folder.display()
                ))];
                found.extend(superseded.into_iter().map(|path| Found::Superseded {
                    path,
                    by: placed.clone(),
                }));
                found.extend(warning.map(Found::Warning));
                found
            }
            Moved::Interrupted => vec![Found::Interrupted],
            Moved::Failed(why) => self.fail(why),
        }
    }

    /// Eden's first external content folder, or why there is none to place in.
    fn content_folder(&self, facts: &Facts) -> Result<PathBuf, String> {
        let eden = facts.eden.as_ref().map_err(Clone::clone)?;
        let folder = eden.content_folder.clone().ok_or_else(|| {
            "Eden has no external content folder: add one in Eden's Settings \u{2192} General \u{2192} External Content"
                .to_owned()
        })?;
        if folder.is_dir() {
            Ok(folder)
        } else {
            Err(format!(
                "Eden's external content folder {} was not found: is its drive connected?",
                folder.display()
            ))
        }
    }
}
