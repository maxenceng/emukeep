//! PS4 downloads: extracted games, updates and DLC (folders holding `sce_sys/param.sfo`) and the
//! `.pkg` packages they come in.
//!
//! A package is extracted by the user's `ps4-pkg-tool` into a scratch folder and judged on disk:
//! it worked only when exactly one folder holding `sce_sys/param.sfo` is left. What it holds is
//! told by its `param.sfo`: a game (`gd`) goes to the first install dir shadPS4's settings enable
//! and gets a serial file in ES-DE's `ps4` folder and a game list entry started by serial; an
//! update (`gp`) goes beside its game as `<TITLE_ID>-UPDATE`; DLC (`ac`) goes to the addon dir as
//! `<TITLE_ID>/<label>`. emukeep never writes shadPS4's settings or ES-DE's systems.

mod facts;
mod found;
mod library;
mod package;
mod place;
mod version;

pub use facts::{BY_SERIAL, Facts, SYSTEM, Shadps4Facts, facts_of};

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::pass::{Found, Importer, safe_name};
use crate::adapters::{Adapter, AdapterRegistry, ProcessList, RunState};
use crate::import::library::Library;
use place::{Kind, Unit};

/// What the machine has to import with, and how long it may take.
#[derive(Debug, Clone)]
pub struct Options {
    /// `ps4-pkg-tool`, or why there is none.
    pub ps4_pkg_tool: Result<PathBuf, String>,
    /// How long `ps4-pkg-tool` may take on one package: a 50 GB game takes minutes.
    pub extraction: Duration,
    /// The bytes free on the filesystem of a path, or why they cannot be told.
    pub free_space: fn(&Path) -> Result<u64, String>,
}

impl Options {
    /// The defaults, with `ps4_pkg_tool` and `free_space` as the machine has them: the command
    /// that composes the importer hands in how free space is read.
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

/// The importer of the `ps4` system.
pub struct Ps4Importer {
    registry: AdapterRegistry,
    processes: Box<dyn ProcessList>,
    options: Options,
    /// Asked of the adapters once, when the first thing needs it.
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
        Job {
            importer: self,
            title,
            single: contents.count() == 1,
            interrupted,
        }
        .run(&contents)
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

    /// A base game before an update: an item holding only updates, extracted or packaged, comes
    /// after the rest.
    fn order(&self, item: &Path) -> u8 {
        u8::from(found::is_update_item(item))
    }
}

/// One tree being imported.
struct Job<'a> {
    importer: &'a Ps4Importer,
    /// The name the download goes by, cleaned.
    title: &'a str,
    /// Whether the tree holds one thing, which then takes the download's name.
    single: bool,
    interrupted: &'a dyn Fn() -> bool,
}

impl Job<'_> {
    /// Imports what the tree holds: extracted folders, then packages; an update waits until every
    /// game and DLC of the tree is placed.
    fn run(&self, contents: &found::Contents) -> Vec<Found> {
        let mut found = Vec::new();
        let mut updates = Vec::new();
        let folders = contents
            .folders
            .iter()
            .map(|folder| Ok(Unit::folder(folder.clone())));
        // Lazy: a package is extracted when its turn comes.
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

    /// ES-DE's `ps4` folder and list, or why a game cannot be given an entry.
    fn library(&self) -> Result<Library, String> {
        Library::of(SYSTEM, &self.facts().rom)
    }

    /// shadPS4's facts, or why there are none.
    fn shadps4(&self) -> Result<&Shadps4Facts, String> {
        self.facts().shadps4.as_ref().map_err(Clone::clone)
    }

    /// The name a game is given in the library: the download's when the tree holds only it, else
    /// the title its `param.sfo` gives, else `fallback`.
    fn title_for(&self, sfo_title: Option<&str>, fallback: &str) -> String {
        if self.single {
            return self.title.to_owned();
        }
        safe_name(sfo_title.unwrap_or(fallback))
    }
}

/// Adds what one thing came to; whether it says the run was interrupted, so nothing else is done.
fn absorb(found: &mut Vec<Found>, done: Vec<Found>) -> bool {
    let stop = done.contains(&Found::Interrupted);
    found.extend(done);
    stop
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
