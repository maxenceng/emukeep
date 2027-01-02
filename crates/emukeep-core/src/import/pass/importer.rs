use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::intent::{IMPORT_SYSTEMS, import_systems_text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Imported(String),
    AlreadyInLibrary(String),
    Failed { path: PathBuf, reason: String },
    Warning(String),
    Superseded { path: PathBuf, by: String },
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recovered {
    PutInPlace(String),
    Unneeded { path: PathBuf, why: String },
    Warning(String),
}

pub struct Recovery<'a> {
    pub waiting: bool,
    pub finish: Box<dyn FnOnce() -> Vec<Recovered> + 'a>,
}

pub trait Importer {
    fn import(&self, tree: &Path, title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found>;

    fn held(&self) -> Option<String> {
        None
    }

    fn recovery(&self) -> Option<Recovery<'_>> {
        None
    }

    fn order(&self, item: &Path) -> u8 {
        let _ = item;
        0
    }

    fn companions(&self, item: &Path) -> Vec<PathBuf> {
        let _ = item;
        Vec::new()
    }
}

#[derive(Default)]
pub struct Importers {
    by_system: BTreeMap<String, Box<dyn Importer>>,
}

impl Importers {
    pub fn none() -> Self {
        Self::default()
    }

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
