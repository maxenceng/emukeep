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

pub(super) struct Described {
    pub folder: PathBuf,
    pub title: Title,
    pub kind: Option<WiiuContentType>,
    pub long_name: Option<String>,
}

pub(super) struct Installed {
    pub path: PathBuf,
    pub version: Result<u32, String>,
}

pub(super) struct Target {
    pub parent: PathBuf,
    pub destination: PathBuf,
    pub installed: Option<Installed>,
    pub elsewhere: Option<Installed>,
}

impl Job<'_> {
    pub(super) fn entry_library(&self) -> Result<Library, String> {
        if let Some(why) = self.facts().missing_entry_support() {
            return Err(why);
        }
        Library::of(super::SYSTEM, &self.facts().rom)
    }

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
                    match put_new(
                        &one.folder,
                        &target.destination,
                        self.interrupted,
                        &mut journal,
                    ) {
                        Ok(left) => self.left.borrow_mut().extend(left),
                        Err(stopped) => return self.stopped(one, journal, stopped),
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
                            Ok((aside, left)) => {
                                self.left.borrow_mut().extend(left);
                                (
                                    format!(
                                        "v{version} replaced v{old} in {}",
                                        target.parent.display()
                                    ),
                                    Some((aside, format!("v{version}"))),
                                )
                            }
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
                self.left.borrow_mut().extend(journal.undo());
                vec![Found::Interrupted]
            }
        }
    }
}

enum Entry {
    None,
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
