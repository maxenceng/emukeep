mod dump;
mod entry;
mod facts;
mod folder;
mod found;
mod image;
mod installed;
mod place;
mod put;
mod recover;
mod title;
mod version;

pub use facts::{BY_TITLE_ID, CemuFacts, ENTRY_EXTENSION, Facts, SYSTEM, facts_of};

use std::cell::{OnceCell, RefCell};
use std::path::Path;

use super::pass::{Found, Importer, Recovery};
use super::swap::survey;
use crate::adapters::{Adapter, AdapterRegistry, ProcessList, RunState};

pub struct WiiuImporter {
    registry: AdapterRegistry,
    processes: Box<dyn ProcessList>,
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
            left: RefCell::default(),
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
        found.extend(job.left.into_inner().into_iter().map(Found::Warning));
        found
    }

    fn recovery(&self) -> Option<Recovery<'_>> {
        let cemu = self.facts().cemu.as_ref().ok()?;
        let (folders, problems) = recover::folders(cemu);
        survey(folders, problems, &recover::WiiuUpdates::of(cemu))
    }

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

enum Unit {
    Folder,
    Dump,
    Image,
}

struct Job<'a> {
    importer: &'a WiiuImporter,
    title: &'a str,
    single: bool,
    interrupted: &'a dyn Fn() -> bool,
    left: RefCell<Vec<String>>,
}

impl Job<'_> {
    fn facts(&self) -> &Facts {
        self.importer.facts()
    }
}

fn fail(path: &Path, reason: impl Into<String>) -> Found {
    Found::Failed {
        path: path.to_owned(),
        reason: reason.into(),
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
