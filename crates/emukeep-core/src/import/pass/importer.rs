//! The seam between the import pass and a system's own files: the pass settles, extracts, trashes
//! and reports; an importer knows what a Switch, PS3, PS4 or Wii U download is and where it goes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What an importer found in a tree, one for each thing it recognised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Imported. The text says what, as the log and the notification show it.
    Imported(String),
    /// Already in the library: nothing was imported, and its source is consumed all the same.
    AlreadyInLibrary(String),
    /// Recognised and could not be imported. `path` is the file or folder at fault, inside the
    /// tree: it goes to the failed folder.
    Failed { path: PathBuf, reason: String },
    /// The run was interrupted before this was done. Whatever the importer had started is undone,
    /// and what it was working on is where it was.
    Interrupted,
}

/// What handles one system's files.
pub trait Importer {
    /// Looks in `tree`, a file or a folder (extracted from an archive, or as it was downloaded),
    /// and imports whatever it recognises. Nothing found is an empty list. `title` is the name
    /// the download goes by, cleaned. An importer that moves what it imports leaves the rest in
    /// place: the pass trashes what is left of the item once every found thing is done.
    ///
    /// `interrupted` says whether the run was asked to stop; an importer that sees it undoes what
    /// it has half done and answers [`Found::Interrupted`].
    fn import(&self, tree: &Path, title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found>;
}

/// The importers there are, by system. A system with none is not handled: its watch folder is
/// left as it is.
#[derive(Default)]
pub struct Importers {
    by_system: BTreeMap<String, Box<dyn Importer>>,
}

impl Importers {
    /// No importer for any system.
    pub fn none() -> Self {
        Self::default()
    }

    /// These importers plus `importer` for `system`.
    #[must_use]
    pub fn with(mut self, system: &str, importer: impl Importer + 'static) -> Self {
        self.by_system.insert(system.to_owned(), Box::new(importer));
        self
    }

    pub fn get(&self, system: &str) -> Option<&dyn Importer> {
        self.by_system.get(system).map(AsRef::as_ref)
    }

    /// The systems that have an importer.
    pub fn systems(&self) -> impl Iterator<Item = &str> {
        self.by_system.keys().map(String::as_str)
    }
}
