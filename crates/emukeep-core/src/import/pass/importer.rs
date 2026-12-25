//! The seam between the import pass and a system's own files: the pass settles, extracts, trashes
//! and reports; an importer knows what a Switch, PS3, PS4 or Wii U download is and where it goes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::intent::{IMPORT_SYSTEMS, import_systems_text};

/// What an importer found in a tree, one for each thing it recognised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Imported. The text says what, as the log and the notification show it.
    Imported(String),
    /// Already in the library: nothing was imported, and its source is consumed all the same.
    AlreadyInLibrary(String),
    /// Recognised and could not be imported. `path` is the file or folder at fault, inside the
    /// tree: it goes to the failed folder, or the whole item does when everything found failed.
    Failed { path: PathBuf, reason: String },
    /// Something worth saying that is not a failure: it goes to the log, the report and the
    /// notification. It does not count as something found.
    Warning(String),
    /// A file of the library that importing something else made redundant: the pass sends it to
    /// the Trash. `by` names what replaced it.
    Superseded { path: PathBuf, by: String },
    /// The run was interrupted before this was done. Whatever the importer had started is undone,
    /// and what it was working on is where it was.
    Interrupted,
}

/// What handles one system's files.
pub trait Importer {
    /// Looks in `tree`, a file or a folder (extracted from an archive, or as it was downloaded),
    /// and imports whatever it recognises. Nothing found is an empty list. `title` is the name
    /// the download goes by, cleaned. An importer that moves what it imports leaves the rest in
    /// place: the pass trashes what is left of the item once every found thing is done and
    /// something was imported or skipped.
    ///
    /// `interrupted` says whether the run was asked to stop; an importer that sees it undoes what
    /// it has half done and answers [`Found::Interrupted`].
    fn import(&self, tree: &Path, title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found>;

    /// Why the system's items are held for a later run, when they are: a program that reads or
    /// writes what importing changes is running (ES-DE, or the emulator), or the machine cannot
    /// take any of them (the emulator is not found, or ES-DE has no command to start what would
    /// be imported), so no item is at fault. The pass then touches none of them, archives
    /// included. Asked before each pass that has an item to hand over.
    fn held(&self) -> Option<String> {
        None
    }

    /// Where `item` goes in the pass's order: items are handed over by name, those of a lower
    /// number first. An importer whose items depend on one another (an update on its game) puts
    /// the dependent ones last. Items the importer cannot tell apart before it opens them are 0.
    fn order(&self, item: &Path) -> u8 {
        let _ = item;
        0
    }

    /// The files beside `item` that belong to it, as a disc key belongs beside its disc image. The
    /// pass never hands one over alone while its item is there: it waits until they have all
    /// settled, hands over the item, and consumes them or sends them to the failed folder with it.
    /// The importer may name one as failed.
    fn companions(&self, item: &Path) -> Vec<PathBuf> {
        let _ = item;
        Vec::new()
    }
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

    /// These importers plus `importer` for `system`, which must be one of [`IMPORT_SYSTEMS`]: an
    /// importer under any other name would never be asked, so that is refused where it is made.
    ///
    /// # Panics
    ///
    /// When `system` is not one of [`IMPORT_SYSTEMS`].
    #[must_use]
    pub fn with(mut self, system: &str, importer: impl Importer + 'static) -> Self {
        assert!(
            IMPORT_SYSTEMS.contains(&system),
            "`{system}` is no system `import` handles: expected {}",
            import_systems_text()
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Nothing;

    impl Importer for Nothing {
        fn import(&self, _: &Path, _: &str, _: &dyn Fn() -> bool) -> Vec<Found> {
            Vec::new()
        }
    }

    #[test]
    fn an_importer_is_registered_under_a_system_import_handles() {
        let importers = Importers::none().with("switch", Nothing);
        assert!(importers.get("switch").is_some());
    }

    #[test]
    #[should_panic(expected = "`Switch` is no system `import` handles")]
    fn an_importer_under_any_other_name_is_refused() {
        let _ = Importers::none().with("Switch", Nothing);
    }
}
