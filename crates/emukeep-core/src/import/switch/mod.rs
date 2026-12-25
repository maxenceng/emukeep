//! Switch downloads: base games, updates and DLC, told apart by their title ids.
//!
//! A base game goes to ES-DE's `switch` folder. An update or DLC goes to the first external content
//! folder of Eden's `qt-config.ini`, which emukeep reads and never writes. A compressed file
//! (`.nsz`, `.xcz`) is kept as it is when the installed Eden reads it, and decompressed with the
//! user's `nsz` when not.

mod container;
mod content;
mod facts;
mod library;
mod nsz;

mod title;

pub use facts::{EdenFacts, Facts, SYSTEM, facts, facts_of};
pub use title::{title_id_in, version_in};

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use super::pass::{Found, Importer};
use crate::adapters::{AdapterRegistry, SwitchContentType, SwitchTitleId};
use crate::import::place::{Moved, free_name, move_file};
use container::Compression;
use library::{EXTENSIONS, Held, extension_of, scan};
use nsz::Decompressed;

/// What the user chose, and what the machine has.
#[derive(Debug, Clone)]
pub struct Options {
    /// Keep every version of an update, not just the newest.
    pub keep_old_updates: bool,
    /// The `nsz` program, or why there is none.
    pub nsz: Result<PathBuf, String>,
}

/// The importer of the `switch` system.
pub struct SwitchImporter {
    registry: AdapterRegistry,
    options: Options,
    /// Asked of the adapters once, when the first file needs it.
    facts: OnceCell<Facts>,
}

impl SwitchImporter {
    pub fn new(registry: AdapterRegistry, options: Options) -> Self {
        Self {
            registry,
            options,
            facts: OnceCell::new(),
        }
    }

    fn facts(&self) -> &Facts {
        self.facts.get_or_init(|| facts(&self.registry))
    }
}

impl Importer for SwitchImporter {
    fn import(&self, tree: &Path, _title: &str, interrupted: &dyn Fn() -> bool) -> Vec<Found> {
        let files = match switch_files(tree) {
            Ok(files) => files,
            Err(reason) => {
                return vec![Found::Failed {
                    path: tree.to_owned(),
                    reason,
                }];
            }
        };
        let mut found = Vec::new();
        for path in files {
            if interrupted() {
                found.push(Found::Interrupted);
                break;
            }
            found.extend(
                Job {
                    importer: self,
                    interrupted,
                    path: &path,
                }
                .run(),
            );
        }
        found
    }
}

/// The Switch files in `tree`, which is one, or a folder with them somewhere in it. A part of the
/// folder that cannot be read is the reason, so no file in it is passed over unsaid.
fn switch_files(tree: &Path) -> Result<Vec<PathBuf>, String> {
    if tree.is_file() {
        let is_one = extension_of(tree).is_some_and(|e| EXTENSIONS.contains(&e.as_str()));
        return Ok(if is_one {
            vec![tree.to_owned()]
        } else {
            Vec::new()
        });
    }
    let mut files: Vec<PathBuf> = scan(tree)?
        .into_iter()
        .map(|held: Held| held.path)
        .collect();
    files.sort();
    Ok(files)
}

/// One file being imported.
pub(super) struct Job<'a> {
    importer: &'a SwitchImporter,
    interrupted: &'a dyn Fn() -> bool,
    path: &'a Path,
}

/// Where a file goes, and what it takes to put it there.
pub(super) struct Plan {
    folder: PathBuf,
    /// What it is.
    content: SwitchContentType,
    /// The installed files that placing it replaces.
    superseded: Vec<PathBuf>,
    warning: Option<String>,
}

impl Job<'_> {
    fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    fn fail(&self, reason: impl Into<String>) -> Vec<Found> {
        vec![Found::Failed {
            path: self.path.to_owned(),
            reason: reason.into(),
        }]
    }

    fn run(&self) -> Vec<Found> {
        let name = self.name();
        let extension = extension_of(self.path).unwrap_or_default();
        let xci = extension == "xci" || extension == "xcz";
        let inspection = match container::inspect(self.path, xci) {
            Ok(inspection) => inspection,
            Err(why) => return self.fail(why),
        };
        let title = title_id_in(&name).or(inspection.ticket_title);
        let content = title
            .as_ref()
            .map_or(SwitchContentType::Base, SwitchTitleId::content_type);
        let facts = self.importer.facts();
        let plan = match (content, title.as_ref()) {
            (SwitchContentType::Update | SwitchContentType::Dlc, Some(title)) => {
                self.plan_content(&name, content, title, facts)
            }
            _ => self.plan_base(&name, title.as_ref(), facts),
        };
        let plan = match plan {
            Ok(plan) => plan,
            Err(found) => return found,
        };
        let keep = self.kept_compressed(&extension, content, inspection.compression, facts);
        let prepared = match keep {
            Keep::AsItIs => Prepared::plain(self.path, &name),
            Keep::Decompress(why) => match self.decompressed(&name, &extension, why, facts) {
                Ok(prepared) => prepared,
                Err(found) => return found,
            },
        };
        if title.is_none() && plan.content == SwitchContentType::Base {
            match already_by_name(&plan.folder, &prepared) {
                Ok(Some(already)) => return vec![Found::AlreadyInLibrary(already)],
                Ok(None) => {}
                Err(why) => return self.fail(why),
            }
        }
        let placed = free_name(&plan.folder, &prepared.name);
        match move_file(&prepared.path, &plan.folder.join(&placed), self.interrupted) {
            Moved::Done => {
                let mut found = vec![Found::Imported(format!(
                    "imported {} ({}) to {}",
                    prepared.name,
                    plan.content.word(),
                    plan.folder.display()
                ))];
                found.extend(plan.superseded.into_iter().map(|path| Found::Superseded {
                    path,
                    by: placed.clone(),
                }));
                found.extend(plan.warning.map(Found::Warning));
                found
            }
            Moved::Interrupted => vec![Found::Interrupted],
            Moved::Failed(why) => self.fail(why),
        }
    }

    /// A base game: into ES-DE's `switch` folder, unless its title id is there already.
    fn plan_base(
        &self,
        name: &str,
        title: Option<&SwitchTitleId>,
        facts: &Facts,
    ) -> Result<Plan, Vec<Found>> {
        let folder = match &facts.roms {
            Ok(folder) if folder.is_dir() => folder.clone(),
            Ok(folder) => {
                return Err(self.fail(format!(
                    "ES-DE's switch folder {} was not found",
                    folder.display()
                )));
            }
            Err(why) => return Err(self.fail(why.clone())),
        };
        let held = match title {
            Some(_) => scan(&folder).map_err(|why| self.fail(why))?,
            None => Vec::new(),
        };
        if let Some(title) = title
            && let Some(held) = held.iter().find(|held| held.title.as_ref() == Some(title))
        {
            return Err(vec![Found::AlreadyInLibrary(format!(
                "{name} (already in the library as {})",
                held.name
            ))]);
        }
        Ok(Plan {
            folder,
            content: SwitchContentType::Base,
            superseded: Vec::new(),
            warning: None,
        })
    }

    /// Whether a compressed file stays as it is, and if not why it is decompressed.
    fn kept_compressed(
        &self,
        extension: &str,
        content: SwitchContentType,
        compression: Compression,
        facts: &Facts,
    ) -> Keep {
        if !matches!(extension, "nsz" | "xcz") {
            return Keep::AsItIs;
        }
        let reads = facts.eden.as_ref().is_ok_and(|eden| eden.reads_compressed);
        if !reads {
            return Keep::Decompress("the installed Eden does not read .{ext} files as they are");
        }
        if compression == Compression::Solid {
            return Keep::Decompress("it is a solid NCZ, which Eden does not read");
        }
        if content == SwitchContentType::Base && !facts.es_de_lists(&format!(".{extension}")) {
            return Keep::Decompress("ES-DE's switch system does not list .{ext} files");
        }
        Keep::AsItIs
    }

    /// Decompresses the file with `nsz`.
    fn decompressed(
        &self,
        name: &str,
        extension: &str,
        why: &str,
        facts: &Facts,
    ) -> Result<Prepared, Vec<Found>> {
        let why = why.replace("{ext}", extension);
        let program = match &self.importer.options.nsz {
            Ok(program) => program,
            Err(missing) => {
                return Err(self.fail(format!(
                    "{missing}: {name} has to be decompressed because {why}"
                )));
            }
        };
        let keys = facts.eden.as_ref().ok().map(|eden| eden.keys.as_path());
        match nsz::decompress(program, keys, self.path, self.interrupted) {
            Decompressed::Interrupted => Err(vec![Found::Interrupted]),
            Decompressed::Failed(reason) => Err(self.fail(reason)),
            Decompressed::Made { file, _scratch } => {
                let made = if extension == "xcz" { "xci" } else { "nsp" };
                let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
                Ok(Prepared {
                    path: file,
                    name: format!("{stem}.{made}"),
                    _scratch: Some(_scratch),
                })
            }
        }
    }
}

/// Whether the file stays compressed.
enum Keep {
    AsItIs,
    /// It is decompressed, because of this.
    Decompress(&'static str),
}

/// The file to place, and the name it is placed under.
struct Prepared {
    path: PathBuf,
    name: String,
    /// What holds `path`, when `nsz` made it.
    _scratch: Option<tempfile::TempDir>,
}

impl Prepared {
    fn plain(path: &Path, name: &str) -> Self {
        Self {
            path: path.to_owned(),
            name: name.to_owned(),
            _scratch: None,
        }
    }
}

/// What says a base game with no title id is in `folder` already: a file of its name and size.
fn already_by_name(folder: &Path, file: &Prepared) -> Result<Option<String>, String> {
    let size = std::fs::metadata(&file.path)
        .map_err(|err| format!("{} cannot be read: {err}", file.path.display()))?
        .len();
    Ok(scan(folder)?
        .iter()
        .any(|held| held.name == file.name && held.size == size)
        .then(|| {
            format!(
                "{} (a file of that name and size is in the library)",
                file.name
            )
        }))
}
