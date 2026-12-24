//! Switch downloads: base games, updates and DLC, told apart by their title ids.
//!
//! A base game goes to ES-DE's `switch` folder. An update or DLC goes to the first external content
//! folder of Eden's `qt-config.ini`, which emukeep reads and never writes. A compressed file
//! (`.nsz`, `.xcz`) is kept as it is when the installed Eden reads it, and decompressed with the
//! user's `nsz` when not.

mod container;
mod content;
mod facts;
mod library;
mod place;
mod title;

pub use facts::{EdenFacts, Facts, facts};
pub use title::{ContentType, TitleId, title_id_in, version_in};

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use super::pass::{Found, Importer};
use crate::adapters::AdapterRegistry;
use library::{EXTENSIONS, Held, extension_of, scan};
use place::{Moved, free_name, move_file};

/// What the user chose, and what the machine has.
#[derive(Debug, Clone)]
pub struct Options {
    /// Keep every version of an update, not just the newest.
    pub keep_old_updates: bool,
    /// The `nsz` program, or why there is none.
    pub nsz: Result<PathBuf, String>,
}

/// The importer of the `switch` system.
pub struct SwitchImporter {
    registry: AdapterRegistry,
    options: Options,
    /// Asked of the adapters once, when the first file needs it.
    facts: OnceCell<Facts>,
}

impl SwitchImporter {
    pub fn new(registry: AdapterRegistry, options: Options) -> Self {
        Self {
            registry,
            options,
            facts: OnceCell::new(),
        }
    }

    fn facts(&self) -> &Facts {
        self.facts.get_or_init(|| facts(&self.registry))
    }
}

impl Importer for SwitchImporter {
    fn import(&self, tree: &Path, _title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found> {
        let mut found = Vec::new();
        for path in switch_files(tree) {
            if interrupted() {
                found.push(Found::Interrupted);
                break;
            }
            found.extend(
                Job {
                    importer: self,
                    interrupted,
                    path: &path,
                }
                .run(),
            );
        }
        found
    }
}

/// The Switch files in `tree`, which is one, or a folder with them somewhere in it.
fn switch_files(tree: &Path) -> Vec<PathBuf> {
    if tree.is_file() {
        let is_one = extension_of(tree).is_some_and(|e| EXTENSIONS.contains(&e.as_str()));
        return if is_one {
            vec![tree.to_owned()]
        } else {
            Vec::new()
        };
    }
    let mut files: Vec<PathBuf> = scan(tree).into_iter().map(|held: Held| held.path).collect();
    files.sort();
    files
}

/// One file being imported.
struct Job<'a> {
    importer: &'a SwitchImporter,
    interrupted: &'a dyn Fn() -> bool,
    path: &'a Path,
}

impl Job<'_> {
    fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    fn fail(&self, reason: impl Into<String>) -> Vec<Found> {
        vec![Found::Failed {
            path: self.path.to_owned(),
            reason: reason.into(),
        }]
    }

    fn run(&self) -> Vec<Found> {
        let name = self.name();
        let extension = extension_of(self.path).unwrap_or_default();
        let xci = extension == "xci" || extension == "xcz";
        let inspection = match container::inspect(self.path, xci) {
            Ok(inspection) => inspection,
            Err(why) => return self.fail(why),
        };
        let title = title_id_in(&name).or(inspection.ticket_title);
        let content = title
            .as_ref()
            .map_or(ContentType::Base, TitleId::content_type);
        let facts = self.importer.facts();
        match content {
            ContentType::Base => self.base(&name, title.as_ref(), facts),
            ContentType::Update | ContentType::Dlc => match title.as_ref() {
                Some(title) => self.content(&name, content, title, facts),
                None => self.base(&name, None, facts),
            },
        }
    }

    /// A base game: into ES-DE's `switch` folder.
    fn base(&self, name: &str, title: Option<&TitleId>, facts: &Facts) -> Vec<Found> {
        let folder = match &facts.roms {
            Ok(folder) if folder.is_dir() => folder,
            Ok(folder) => {
                return self.fail(format!(
                    "ES-DE's switch folder {} was not found",
                    folder.display()
                ));
            }
            Err(why) => return self.fail(why.clone()),
        };
        let held = scan(folder);
        if let Some(title) = title
            && let Some(already) = held.iter().find(|held| held.title.as_ref() == Some(title))
        {
            return vec![Found::AlreadyInLibrary(format!(
                "{name} (already in the library as {})",
                already.name
            ))];
        }
        let size = std::fs::metadata(self.path).map_or(0, |meta| meta.len());
        if title.is_none()
            && held
                .iter()
                .any(|held| held.name == name && held.size == size)
        {
            return vec![Found::AlreadyInLibrary(format!(
                "{name} (a file of that name and size is in the library)"
            ))];
        }
        let placed = free_name(folder, name);
        match move_file(self.path, &folder.join(&placed), self.interrupted) {
            Moved::Done => vec![Found::Imported(format!(
                "imported {name} (base game) to {}",
                folder.display()
            ))],
            Moved::Interrupted => vec![Found::Interrupted],
            Moved::Failed(why) => self.fail(why),
        }
    }
}
