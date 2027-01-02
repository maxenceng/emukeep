mod dkey;
mod facts;
mod folder;
mod found;
mod image;
mod iso;
mod library;
mod package;
mod pkg;

pub use facts::{Facts, Rpcs3Facts, SYSTEM, facts_of, read_version};

use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::pass::{Found, Importer, safe_name};
use crate::adapters::{Adapter, AdapterRegistry, ProcessList, RunState};
use crate::import::library::Library;
use found::{Contents, extension_of};

#[derive(Debug, Clone)]
pub struct Options {
    pub ps3dec: Result<PathBuf, String>,
    pub seven_zip: Option<PathBuf>,
    pub waits: Waits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waits {
    pub install: Duration,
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

pub struct Ps3Importer {
    registry: AdapterRegistry,
    processes: Box<dyn ProcessList>,
    options: Options,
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
            left: RefCell::default(),
        };
        let mut found = job.run(&contents);
        found.extend(job.left.into_inner().into_iter().map(Found::Warning));
        found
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
        let running = checks.into_iter().find_map(|(name, state)| match state {
            RunState::Running => Some(format!("{name} is running")),
            RunState::CannotList => Some(format!(
                "the running programs cannot be listed, so whether {name} is running is not known"
            )),
            RunState::NotRunning | RunState::Undeclared => None,
        });
        running.or_else(|| self.facts().rpcs3.as_ref().err().cloned())
    }

    fn companions(&self, item: &Path) -> Vec<PathBuf> {
        if extension_of(item).as_deref() != Some("iso") || !item.is_file() {
            return Vec::new();
        }
        image::key_beside(item).into_iter().collect()
    }
}

struct Job<'a> {
    importer: &'a Ps3Importer,
    tree: &'a Path,
    title: &'a str,
    single: bool,
    interrupted: &'a dyn Fn() -> bool,
    left: RefCell<Vec<String>>,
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

    fn library(&self) -> Result<Library, String> {
        Library::of(SYSTEM, &self.facts().rom)
    }

    fn rpcs3(&self) -> Result<&Rpcs3Facts, String> {
        self.facts().rpcs3.as_ref().map_err(Clone::clone)
    }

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

    fn title_for(&self, sfo_title: Option<&str>, fallback: &str) -> String {
        if self.single {
            return self.title.to_owned();
        }
        safe_name(sfo_title.unwrap_or(fallback))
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
