mod facts;
mod found;
mod library;
mod package;
mod place;
mod recover;
mod version;

pub use facts::{BY_SERIAL, Facts, SYSTEM, Shadps4Facts, facts_of};

use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::pass::{Found, Importer, Recovery, safe_name};
use super::swap::survey;
use crate::adapters::{Adapter, AdapterRegistry, ProcessList, RunState};
use crate::import::library::Library;
use place::{Kind, Unit};

#[derive(Debug, Clone)]
pub struct Options {
    pub ps4_pkg_tool: Result<PathBuf, String>,
    pub extraction: Duration,
    pub free_space: fn(&Path) -> Result<u64, String>,
}

impl Options {
    pub fn new(
        ps4_pkg_tool: Result<PathBuf, String>,
        free_space: fn(&Path) -> Result<u64, String>,
    ) -> Self {
        Self {
            ps4_pkg_tool,
            extraction: Duration::from_secs(2 * 3600),
            free_space,
        }
    }
}

pub struct Ps4Importer {
    registry: AdapterRegistry,
    processes: Box<dyn ProcessList>,
    options: Options,
    facts: OnceCell<Facts>,
}

impl Ps4Importer {
    pub fn new(
        registry: AdapterRegistry,
        processes: Box<dyn ProcessList>,
        options: Options,
    ) -> Self {
        Self {
            registry,
            processes,
            options,
            facts: OnceCell::new(),
        }
    }

    fn facts(&self) -> &Facts {
        self.facts
            .get_or_init(|| facts_of(Some(&self.registry.esde()), Some(&self.registry.shadps4())))
    }
}

impl Importer for Ps4Importer {
    fn import(&self, tree: &Path, title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found> {
        let contents = match found::contents(tree) {
            Ok(contents) => contents,
            Err(reason) => return vec![fail(tree, reason)],
        };
        if contents.count() == 0 {
            return Vec::new();
        }
        let job = Job {
            importer: self,
            title,
            single: contents.count() == 1,
            interrupted,
            left: RefCell::default(),
        };
        let mut found = job.run(&contents);
        found.extend(job.left.into_inner().into_iter().map(Found::Warning));
        found
    }

    fn held(&self) -> Option<String> {
        if let Some(why) = self.facts().problem() {
            return Some(why);
        }
        let esde = self.registry.esde();
        let checks = [
            ("ES-DE", Adapter::is_running(&esde, self.processes.as_ref())),
            (
                "shadPS4",
                self.registry.shadps4().is_running(self.processes.as_ref()),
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

    fn recovery(&self) -> Option<Recovery<'_>> {
        let install_dirs = self
            .facts()
            .shadps4
            .as_ref()
            .ok()?
            .install_dirs
            .as_ref()
            .ok()?;
        survey(install_dirs.clone(), Vec::new(), &recover::Ps4Updates)
    }

    fn order(&self, item: &Path) -> u8 {
        u8::from(found::is_update_item(item))
    }
}

struct Job<'a> {
    importer: &'a Ps4Importer,
    title: &'a str,
    single: bool,
    interrupted: &'a dyn Fn() -> bool,
    left: RefCell<Vec<String>>,
}

impl Job<'_> {
    fn run(&self, contents: &found::Contents) -> Vec<Found> {
        let mut found = Vec::new();
        let mut updates = Vec::new();
        let folders = contents
            .folders
            .iter()
            .map(|folder| Ok(Unit::folder(folder.clone())));
        let packages = contents
            .packages
            .iter()
            .map(|package| self.extract(package));
        let mut units = folders.chain(packages);
        loop {
            if (self.interrupted)() {
                found.push(Found::Interrupted);
                return found;
            }
            let Some(unit) = units.next() else { break };
            let described = match unit {
                Ok(unit) => self.describe(unit),
                Err(done) => {
                    if absorb(&mut found, done) {
                        return found;
                    }
                    continue;
                }
            };
            match described {
                Ok(one) if one.kind == Kind::Update => updates.push(one),
                Ok(one) => {
                    if absorb(&mut found, self.place(&one)) {
                        return found;
                    }
                }
                Err(failure) => found.push(failure),
            }
        }
        for one in updates {
            if (self.interrupted)() {
                found.push(Found::Interrupted);
                break;
            }
            if absorb(&mut found, self.place(&one)) {
                break;
            }
        }
        found
    }

    fn facts(&self) -> &Facts {
        self.importer.facts()
    }

    fn library(&self) -> Result<Library, String> {
        Library::of(SYSTEM, &self.facts().rom)
    }

    fn shadps4(&self) -> Result<&Shadps4Facts, String> {
        self.facts().shadps4.as_ref().map_err(Clone::clone)
    }

    fn title_for(&self, sfo_title: Option<&str>, fallback: &str) -> String {
        if self.single {
            return self.title.to_owned();
        }
        safe_name(sfo_title.unwrap_or(fallback))
    }
}

fn absorb(found: &mut Vec<Found>, done: Vec<Found>) -> bool {
    let stop = done.contains(&Found::Interrupted);
    found.extend(done);
    stop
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
