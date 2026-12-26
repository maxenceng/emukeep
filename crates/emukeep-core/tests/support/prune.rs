//! Running `prune` on a fixture machine: the doctor report gives each target's gate, as the binary
//! does, and nothing here reads a real user config.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::prune::{self, Backups, Machine, Report, Request};
use emukeep_core::doctor::{AdapterSource, Feature, Gate, Targets};

use super::doctor::Fixture;

/// Backups kept in a folder of the test's own, each file under its own path, as the real store
/// keeps them. `fail` makes every copy fail.
pub struct Kept {
    folder: PathBuf,
    pub fail: bool,
    pub asked: RefCell<Vec<(String, Vec<PathBuf>)>>,
}

impl Kept {
    pub fn in_dir(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            fail: false,
            asked: RefCell::new(Vec::new()),
        }
    }

    pub fn folder_path(&self) -> &Path {
        &self.folder
    }

    /// Where `path` is copied to.
    pub fn copy_of(&self, path: &Path) -> PathBuf {
        self.folder.join(path.strip_prefix("/").unwrap_or(path))
    }
}

impl Backups for Kept {
    fn keep(&self, target: &str, files: &[PathBuf]) -> Result<(), String> {
        self.asked
            .borrow_mut()
            .push((target.to_owned(), files.to_vec()));
        if self.fail {
            return Err("the disk is full".to_owned());
        }
        for file in files {
            let to = self.copy_of(file);
            fs::create_dir_all(to.parent().expect("a parent")).map_err(|e| e.to_string())?;
            fs::copy(file, &to).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn folder(&self) -> &Path {
        &self.folder
    }
}

/// `prune` of the named targets (all when none) on the fixture machine; `apply` writes.
pub fn run(
    fixture: &Fixture,
    registry: &AdapterRegistry,
    names: &[&str],
    apply: bool,
    backups: &Kept,
) -> Report {
    let report = fixture.examine_with(registry as &dyn AdapterSource);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    let gate = |name: &str| report.admission(name);
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    prune::run(
        intent,
        &Machine {
            adapters: registry,
            processes: fixture.processes.as_ref(),
            gate: &gate,
            catalog: registry,
            backups,
        },
        &Request {
            targets: &names,
            apply,
            force: false,
        },
    )
}

/// Writes `text` to `relative` under the fixture home.
pub fn write(fixture: &Fixture, relative: &str, text: &str) {
    let path = fixture.home.path().join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create a folder");
    fs::write(path, text).expect("write a fixture file");
}
