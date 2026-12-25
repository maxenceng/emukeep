//! Placing a title found in a tree: a decrypted folder into Cemu's MLC, a NUS dump into Cemu's
//! first game path. Each is put whole or put back: what a step did is kept in a [`Journal`] and
//! undone when a later step fails or the run is interrupted. A base game then gets its `.wiiu`
//! entry, which is part of the same unit: a game that cannot be given one is not installed.

use std::path::PathBuf;

use super::entry;
use super::facts::BY_TITLE_ID;
use super::put::{Stopped, make_folders, put_new, put_over};
use super::title::Title;
use super::version::{Against, against};
use super::{Job, fail, name_of};
use crate::adapters::WiiuContentType;
use crate::import::library::Library;
use crate::import::pass::{Found, safe_name};
use crate::import::undo::Journal;

/// A title found in the tree, as its folder tells it.
pub(super) struct Described {
    /// The folder in the tree, which fails when the title cannot be placed.
    pub folder: PathBuf,
    pub title: Title,
    pub kind: Option<WiiuContentType>,
    /// The name its entry is given: `meta.xml`'s long name, when it has one.
    pub long_name: Option<String>,
}

/// The title as it is installed.
pub(super) struct Installed {
    pub path: PathBuf,
    /// Its version, or why that cannot be read.
    pub version: Result<u32, String>,
}

/// Where a title goes, and what is there already.
pub(super) struct Target {
    /// The folder the title's own folder is made in.
    pub parent: PathBuf,
    /// Where a title not installed goes.
    pub destination: PathBuf,
    pub installed: Option<Installed>,
    /// The newest copy in the other storages Cemu reads, which a title not newer than it is
    /// judged already in the library against.
    pub elsewhere: Option<Installed>,
}

impl Job<'_> {
    /// The reason a base game cannot be given an entry, or the folder and list it is written in.
    pub(super) fn entry_library(&self) -> Result<Library, String> {
        if let Some(why) = self.facts().missing_entry_support() {
            return Err(why);
        }
        Library::of(super::SYSTEM, &self.facts().rom)
    }

    /// Places `one` at `target`, and gives a base game its entry.
    pub(super) fn place(&self, one: &Described, target: &Target) -> Vec<Found> {
        let wants_entry = one.kind == Some(WiiuContentType::Base);
        let library = if wants_entry {
            match self.entry_library() {
                Ok(library) => Some(library),
                Err(why) => return vec![fail(&one.folder, why)],
            }
        } else {
            None
        };
        let id = one.title.id.as_str();
        let name = name_of(&one.folder);
        let version = one.title.version;
        let mut journal = Journal::default();
        // A copy as new in another storage Cemu reads is what the title is in the library as.
        let elsewhere = match &target.elsewhere {
            Some(Installed {
                version: Err(why), ..
            }) => {
                return vec![fail(
                    &one.folder,
                    format!("{why}: the installed one is kept"),
                )];
            }
            Some(Installed {
                path,
                version: Ok(newer),
            }) if *newer >= version => Some((path.display().to_string(), *newer)),
            _ => None,
        };
        let installed = target
            .installed
            .as_ref()
            .map(|one| one.version.clone().map(|version| (&one.path, version)));
        // What the title is in the library as, when it is installed already in this version or a
        // newer one: it is then only given its entry, if it has none.
        let mut already = None;
        let (how, superseded) = if let Some((at, newer)) = elsewhere {
            already = Some(if newer == version {
                format!("v{version} is installed already in {at}")
            } else {
                format!("v{version} is older: v{newer} is installed in {at}")
            });
            (format!("v{newer} was installed already in {at}"), None)
        } else {
            match installed {
                None => {
                    if let Err(why) = make_folders(&target.parent, &mut journal) {
                        return self.undone(one, journal, why);
                    }
                    if let Err(stopped) = put_new(
                        &one.folder,
                        &target.destination,
                        self.interrupted,
                        &mut journal,
                    ) {
                        return self.stopped(one, journal, stopped);
                    }
                    (format!("installed in {}", target.parent.display()), None)
                }
                Some(Err(why)) => {
                    return vec![fail(
                        &one.folder,
                        format!("{why}: the installed one is kept"),
                    )];
                }
                Some(Ok((path, installed))) => match against(version, installed) {
                    Against::Same => {
                        already = Some(format!("v{version} is installed already"));
                        ("was installed already".to_owned(), None)
                    }
                    Against::Older(newer) => {
                        already = Some(format!("v{version} is older: v{newer} is installed"));
                        (format!("v{newer} was installed already"), None)
                    }
                    Against::Newer(old) => {
                        let aside = format!(
                            "{} (replaced v{old})",
                            path.file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                        );
                        match put_over(&one.folder, path, &aside, self.interrupted, &mut journal) {
                            Ok(aside) => (
                                format!(
                                    "v{version} replaced v{old} in {}",
                                    target.parent.display()
                                ),
                                Some((aside, format!("v{version}"))),
                            ),
                            Err(stopped) => return self.stopped(one, journal, stopped),
                        }
                    }
                },
            }
        };
        if (self.interrupted)() {
            return self.stopped(one, journal, Stopped::Interrupted);
        }
        let entry = match &library {
            Some(library) => match self.entry(one, library, &mut journal) {
                Ok(entry) => entry,
                Err(why) => return self.undone(one, journal, why),
            },
            None => Entry::None,
        };
        if let Some(already) = already
            && matches!(entry, Entry::None | Entry::Already(_))
        {
            let held = match &entry {
                Entry::Already(held) => format!(", and {held} is its entry"),
                _ => String::new(),
            };
            return vec![Found::AlreadyInLibrary(format!(
                "{name} ({id}, {already}{held})"
            ))];
        }
        let mut found = vec![Found::Imported(format!(
            "{name} ({id}) {how}{}",
            entry.describe(library.as_ref())
        ))];
        found.extend(superseded.map(|(path, by)| Found::Superseded { path, by }));
        found
    }

    /// Gives the base game its `.wiiu` file, unless one holds its title id.
    fn entry(
        &self,
        one: &Described,
        library: &Library,
        journal: &mut Journal,
    ) -> Result<Entry, String> {
        if let Some(held) = entry::holding(library, &one.title.id)? {
            return Ok(Entry::Already(held));
        }
        let name = match (&one.long_name, self.single) {
            (Some(long), _) => long.clone(),
            (None, true) => self.title.to_owned(),
            (None, false) => safe_name(&name_of(&one.folder)),
        };
        let stem = library.free_stem(&name, &[super::SYSTEM]);
        let file = library.write_serial(&stem, one.title.id.as_str(), journal)?;
        library.add_entry(&file, &stem, BY_TITLE_ID, journal)?;
        Ok(Entry::Written(file))
    }

    /// A failure after some steps were done: they are put back, and what could not be is said.
    pub(super) fn undone(&self, one: &Described, journal: Journal, why: String) -> Vec<Found> {
        let mut reason = why;
        for problem in journal.undo() {
            reason.push_str("; ");
            reason.push_str(&problem);
        }
        vec![fail(&one.folder, reason)]
    }

    fn stopped(&self, one: &Described, journal: Journal, stopped: Stopped) -> Vec<Found> {
        match stopped {
            Stopped::Failed(why) => self.undone(one, journal, why),
            Stopped::Interrupted => {
                // What cannot be put back is not reported: the run is over and the next one sees it.
                let _ = journal.undo();
                vec![Found::Interrupted]
            }
        }
    }
}

/// What a base game's entry came to.
enum Entry {
    /// Not a base game: it has none.
    None,
    /// A `.wiiu` file held the title id already.
    Already(String),
    Written(String),
}

impl Entry {
    fn describe(&self, library: Option<&Library>) -> String {
        match (self, library) {
            (Self::Already(held), Some(library)) => {
                format!(
                    "; {held} in {} is its entry already",
                    library.roms.display()
                )
            }
            (Self::Written(file), Some(library)) => {
                format!(", as {file} in {}", library.roms.display())
            }
            _ => String::new(),
        }
    }
}
