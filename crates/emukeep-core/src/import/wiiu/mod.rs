//! Wii U downloads: image files, decrypted folders and NUS dumps.
//!
//! An image (`.wua`, `.wud`, `.wux`, `.wuhb`) goes to ES-DE's `wiiu` folder. A decrypted folder
//! (`code/app.xml` and `meta/meta.xml`) is installed into Cemu's MLC, where Cemu's own install
//! puts it, and a base game gets a `.wiiu` file holding its title id in ES-DE's `wiiu` folder,
//! which `cemu -t` starts. A NUS dump (`title.tmd` and `.app` files) cannot live in the MLC: it
//! goes whole to Cemu's first game path. emukeep never writes Cemu's settings or ES-DE's systems.

mod dump;
mod entry;
mod facts;
mod folder;
mod found;
mod image;
mod installed;
mod place;
mod put;
mod title;
mod version;

pub use facts::{BY_TITLE_ID, CemuFacts, ENTRY_EXTENSION, Facts, SYSTEM, facts_of};

use std::cell::OnceCell;
use std::path::Path;

use super::pass::{Found, Importer};
use crate::adapters::{Adapter, AdapterRegistry, ProcessList, RunState};

/// The importer of the `wiiu` system.
pub struct WiiuImporter {
    registry: AdapterRegistry,
    processes: Box<dyn ProcessList>,
    /// Asked of the adapters once, when the first thing needs it.
    facts: OnceCell<Facts>,
}

impl WiiuImporter {
    pub fn new(registry: AdapterRegistry, processes: Box<dyn ProcessList>) -> Self {
        Self {
            registry,
            processes,
            facts: OnceCell::new(),
        }
    }

    fn facts(&self) -> &Facts {
        self.facts
            .get_or_init(|| facts_of(Some(&self.registry.esde()), Some(&self.registry.cemu())))
    }
}

impl Importer for WiiuImporter {
    fn import(&self, tree: &Path, title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found> {
        let contents = match found::contents(tree) {
            Ok(contents) => contents,
            Err(reason) => return vec![fail(tree, reason)],
        };
        let job = Job {
            importer: self,
            title,
            single: contents.count() == 1,
            interrupted,
        };
        let mut found = Vec::new();
        let units = contents
            .folders
            .iter()
            .map(|folder| (folder, Unit::Folder))
            .chain(contents.dumps.iter().map(|dump| (dump, Unit::Dump)))
            .chain(contents.images.iter().map(|image| (image, Unit::Image)));
        for (path, unit) in units {
            if interrupted() {
                found.push(Found::Interrupted);
                break;
            }
            found.extend(match unit {
                Unit::Folder => job.folder(path),
                Unit::Dump => job.dump(path),
                Unit::Image => job.image(path),
            });
        }
        found
    }

    /// Cemu is running, and replacing a title it has open would break it; or ES-DE is, which
    /// writes its game lists when it quits over the entry a base game is given.
    fn held(&self) -> Option<String> {
        let esde = self.registry.esde();
        let checks = [
            ("ES-DE", Adapter::is_running(&esde, self.processes.as_ref())),
            (
                "Cemu",
                self.registry.cemu().is_running(self.processes.as_ref()),
            ),
        ];
        checks.into_iter().find_map(|(name, state)| match state {
            RunState::Running => Some(format!("{name} is running")),
            RunState::CannotList => Some(format!(
                "the running programs cannot be listed, so whether {name} is running is not known"
            )),
            RunState::NotRunning | RunState::Undeclared => None,
        })
    }
}

/// What a unit of the tree is.
enum Unit {
    Folder,
    Dump,
    Image,
}

/// One tree being imported.
struct Job<'a> {
    importer: &'a WiiuImporter,
    /// The name the download goes by, cleaned.
    title: &'a str,
    /// Whether the tree holds one thing, which then names a game that has no name of its own.
    single: bool,
    interrupted: &'a dyn Fn() -> bool,
}

impl Job<'_> {
    fn facts(&self) -> &Facts {
        self.importer.facts()
    }
}

/// `path` failed, for `reason`.
fn fail(path: &Path, reason: impl Into<String>) -> Found {
    Found::Failed {
        path: path.to_owned(),
        reason: reason.into(),
    }
}

/// The name of `path` as a person reads it.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
