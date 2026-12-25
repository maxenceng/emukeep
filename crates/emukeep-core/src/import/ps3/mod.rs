//! PS3 downloads: PSN packages and their licences, games laid out as on the drive, disc folders and
//! disc images.
//!
//! A package is installed by the user's RPCS3 (`rpcs3 --headless --installpkg`) and judged on disk,
//! as RPCS3's exit says nothing. A game installed into RPCS3 gets a serial file in ES-DE's `ps3`
//! folder; a disc folder or image is placed there. Each gets a game list entry naming the command
//! ES-DE starts it with, so the system's own emulator is never changed. An image RPCS3 cannot boot
//! is decrypted with the user's PS3Dec, or extracted with `7z`, first.

mod dkey;
mod facts;
mod folder;
mod found;
mod image;
mod iso;
mod library;
mod package;
mod pkg;
mod sfo;
mod undo;

pub use facts::{Facts, Rpcs3Facts, SYSTEM, facts_of, read_version};

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::pass::{Found, Importer, safe_name};
use crate::adapters::{Adapter, AdapterRegistry, ProcessList, RunState};
use found::{Contents, extension_of};
use library::Library;

/// The tools the importer may run, as the machine has them, and how long each may take.
#[derive(Debug, Clone)]
pub struct Options {
    /// PS3Dec, or why there is none.
    pub ps3dec: Result<PathBuf, String>,
    /// `7z`, which extracts a disc image an older RPCS3 cannot boot; `None` when not installed.
    pub seven_zip: Option<PathBuf>,
    pub waits: Waits,
}

/// How long an outside program may run before it is stopped and what it worked on fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waits {
    /// One RPCS3 install of a package.
    pub install: Duration,
    /// PS3Dec on one image, or `7z` extracting one: a 50 GB disc takes minutes.
    pub image: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            install: Duration::from_secs(3600),
            image: Duration::from_secs(2 * 3600),
        }
    }
}

/// The importer of the `ps3` system.
pub struct Ps3Importer {
    registry: AdapterRegistry,
    processes: Box<dyn ProcessList>,
    options: Options,
    /// Asked of the adapters once, when the first thing needs it.
    facts: OnceCell<Facts>,
}

impl Ps3Importer {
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
        self.facts.get_or_init(|| {
            facts_of(
                Some(&self.registry.esde()),
                Some(&self.registry.rpcs3()),
                &read_version,
            )
        })
    }
}

impl Importer for Ps3Importer {
    fn import(&self, tree: &Path, title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found> {
        let contents = match found::contents(tree) {
            Ok(contents) => contents,
            Err(reason) => {
                return vec![Found::Failed {
                    path: tree.to_owned(),
                    reason,
                }];
            }
        };
        if contents.is_empty() {
            return Vec::new();
        }
        let job = Job {
            importer: self,
            tree,
            title,
            single: contents.games() == 1,
            interrupted,
        };
        job.run(&contents)
    }

    fn held(&self) -> Option<String> {
        let esde = self.registry.esde();
        let checks = [
            ("ES-DE", Adapter::is_running(&esde, self.processes.as_ref())),
            (
                "RPCS3",
                self.registry.rpcs3().is_running(self.processes.as_ref()),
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

    /// A disc image's key: the `.dkey` of its own name beside it.
    fn companions(&self, item: &Path) -> Vec<PathBuf> {
        if extension_of(item).as_deref() != Some("iso") || !item.is_file() {
            return Vec::new();
        }
        image::key_beside(item).into_iter().collect()
    }
}

/// One tree being imported.
struct Job<'a> {
    importer: &'a Ps3Importer,
    tree: &'a Path,
    /// The name the download goes by, cleaned.
    title: &'a str,
    /// Whether the tree holds one game, which then takes the download's name.
    single: bool,
    interrupted: &'a dyn Fn() -> bool,
}

impl Job<'_> {
    fn run(&self, contents: &Contents) -> Vec<Found> {
        let mut found = Vec::new();
        let mut steps: Vec<Box<dyn Fn() -> Vec<Found> + '_>> = Vec::new();
        if contents.packages.is_empty() {
            for licence in &contents.licences {
                steps.push(Box::new(move || self.licence(licence)));
            }
        }
        for package in self.ordered_packages(&contents.packages) {
            steps.push(Box::new(move || {
                self.package(&package, &contents.licences, &contents.edats)
            }));
        }
        for folder in &contents.drive_games {
            steps.push(Box::new(move || self.drive_game(folder)));
        }
        for folder in &contents.disc_folders {
            steps.push(Box::new(move || self.disc_folder(folder)));
        }
        for image in &contents.images {
            steps.push(Box::new(move || self.image(image, &contents.keys)));
        }
        if contents.images.is_empty() {
            for key in &contents.keys {
                found.push(fail(
                    key,
                    "a disc key with no disc image: put it beside its .iso, named after it",
                ));
            }
        }
        for step in steps {
            if (self.interrupted)() {
                found.push(Found::Interrupted);
                break;
            }
            let done = step();
            let stop = done.contains(&Found::Interrupted);
            found.extend(done);
            if stop {
                break;
            }
        }
        found
    }

    /// The packages, games before what goes over them (updates, DLC), each kind in name order.
    fn ordered_packages(&self, packages: &[PathBuf]) -> Vec<PathBuf> {
        let mut ordered: Vec<(bool, PathBuf)> = packages
            .iter()
            .map(|path| {
                let game = pkg::read(path)
                    .is_ok_and(|header| matches!(header.content, Some(pkg::Content::Game) | None));
                (!game, path.clone())
            })
            .collect();
        ordered.sort();
        ordered.into_iter().map(|(_, path)| path).collect()
    }

    fn facts(&self) -> &Facts {
        self.importer.facts()
    }

    /// ES-DE's `ps3` folder and list, or why a game cannot be given an entry.
    fn library(&self) -> Result<Library, String> {
        let facts = self.facts();
        let roms = facts.roms.clone()?;
        if !roms.is_dir() {
            return Err(format!(
                "ES-DE's ps3 folder {} was not found",
                roms.display()
            ));
        }
        Ok(Library {
            roms,
            gamelist: facts.gamelist.clone()?,
            commands: facts.commands.clone(),
        })
    }

    /// RPCS3's facts, or why there are none.
    fn rpcs3(&self) -> Result<&Rpcs3Facts, String> {
        self.facts().rpcs3.as_ref().map_err(Clone::clone)
    }

    /// The `dev_hdd0` folder, which must be there.
    fn dev_hdd0(&self) -> Result<PathBuf, String> {
        let hdd0 = self.rpcs3()?.dev_hdd0.clone()?;
        if hdd0.is_dir() {
            Ok(hdd0)
        } else {
            Err(format!(
                "RPCS3's dev_hdd0 folder {} was not found",
                hdd0.display()
            ))
        }
    }

    /// The name a game is given in the library: the download's when the tree holds only it, else
    /// the title its `PARAM.SFO` gives, else `fallback`.
    fn title_for(&self, sfo_title: Option<&str>, fallback: &str) -> String {
        if self.single {
            return self.title.to_owned();
        }
        safe_name(sfo_title.unwrap_or(fallback))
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
