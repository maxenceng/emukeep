//! Placing what a tree holds, told by its `param.sfo`: a game (`gd`) into the first enabled
//! install dir with a serial file and a game list entry, an update (`gp`) beside its game, DLC
//! (`ac`) into the addon dir. Each is put whole or put back: what a step did is kept in a
//! [`Journal`] and undone when a later step fails or the run is interrupted.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

use super::facts::BY_SERIAL;
use super::library::{entry_for_installed, serial_holding};
use super::version::compare;
use super::{Job, fail, name_of};
use crate::import::pass::Found;
use crate::import::place::{Moved, free_name, move_folder};
use crate::import::sfo::Sfo;
use crate::import::undo::Journal;

/// An extracted folder, and where it came from.
pub(super) struct Unit {
    /// The folder holding `sce_sys/param.sfo`.
    pub folder: PathBuf,
    /// What fails when the folder cannot be placed: the folder itself, or the package it was
    /// extracted from.
    pub blamed: PathBuf,
    /// The folder's name as a person reads it, which names DLC with no label in its content id.
    pub name: String,
    /// The scratch folder the folder was extracted into; it goes when this does.
    pub _scratch: Option<tempfile::TempDir>,
}

impl Unit {
    pub(super) fn folder(folder: PathBuf) -> Self {
        Self {
            name: name_of(&folder),
            blamed: folder.clone(),
            folder,
            _scratch: None,
        }
    }
}

/// What a folder is, by its `CATEGORY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Game,
    Update,
    Dlc,
}

/// A folder whose `param.sfo` has been read and found placeable.
pub(super) struct Described {
    pub unit: Unit,
    pub sfo: Sfo,
    pub id: String,
    pub kind: Kind,
}

/// Whether `item` is a folder of extracted updates and nothing else (one, or a download folder
/// holding them), which goes after the games. A package cannot be told before it is opened.
pub(super) fn is_update_folder(item: &Path) -> bool {
    if !item.is_dir() {
        return false;
    }
    let Ok(found) = super::found::contents(item) else {
        return false;
    };
    found.packages.is_empty()
        && !found.folders.is_empty()
        && found.folders.iter().all(|folder| {
            Sfo::read(&folder.join("sce_sys/param.sfo"))
                .is_ok_and(|sfo| sfo.category() == Some("gp"))
        })
}

impl Job<'_> {
    /// Reads the folder's `param.sfo`: what it is, or why it cannot be placed.
    pub(super) fn describe(&self, unit: Unit) -> Result<Described, Found> {
        let file = unit.folder.join("sce_sys/param.sfo");
        let sfo = fs::read(&file)
            .map_err(|err| err.to_string())
            .and_then(|bytes| Sfo::parse(&bytes))
            .map_err(|why| fail(&unit.blamed, format!("its param.sfo cannot be read: {why}")))?;
        let Some(id) = sfo.title_id().map(str::to_owned) else {
            return Err(fail(&unit.blamed, "its param.sfo has no TITLE_ID"));
        };
        if !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(fail(
                &unit.blamed,
                format!("its TITLE_ID `{id}` is not a title id (letters and digits)"),
            ));
        }
        let kind = match sfo.category() {
            Some("gd") if unit.folder.join("eboot.bin").is_file() => Kind::Game,
            Some("gd") => {
                return Err(fail(
                    &unit.blamed,
                    "it is a game (CATEGORY gd) with no eboot.bin",
                ));
            }
            Some("gp") => Kind::Update,
            Some("ac") => Kind::Dlc,
            Some(other) => {
                return Err(fail(
                    &unit.blamed,
                    format!(
                        "its CATEGORY is `{other}`: only gd (a game), gp (an update) and ac (DLC) are imported"
                    ),
                ));
            }
            None => return Err(fail(&unit.blamed, "its param.sfo has no CATEGORY")),
        };
        Ok(Described {
            unit,
            sfo,
            id,
            kind,
        })
    }

    /// Places what was described.
    pub(super) fn place(&self, one: &Described) -> Vec<Found> {
        match one.kind {
            Kind::Game => self.game(one),
            Kind::Update => self.update(one),
            Kind::Dlc => self.dlc(one),
        }
    }

    /// The enabled install dirs, or the item's failure.
    fn install_dirs(&self, one: &Described) -> Result<Vec<PathBuf>, Found> {
        self.shadps4()
            .and_then(|shadps4| shadps4.install_dirs.clone())
            .map_err(|why| fail(&one.unit.blamed, why))
    }

    /// Moves the folder to `destination`, noting it in `journal`.
    fn move_into(
        &self,
        one: &Described,
        destination: &Path,
        journal: &mut Journal,
    ) -> Result<(), Vec<Found>> {
        match move_folder(&one.unit.folder, destination, self.interrupted) {
            Moved::Done => {
                journal.moved(one.unit.folder.clone(), destination.to_owned());
                Ok(())
            }
            Moved::Interrupted => Err(vec![Found::Interrupted]),
            Moved::Failed(why) => Err(vec![fail(&one.unit.blamed, why)]),
        }
    }

    /// A failure after some steps were done: they are put back, and what could not be is said.
    fn undone(&self, one: &Described, journal: Journal, why: String) -> Vec<Found> {
        let mut reason = why;
        for problem in journal.undo() {
            reason.push_str("; ");
            reason.push_str(&problem);
        }
        vec![fail(&one.unit.blamed, reason)]
    }

    /// The run was interrupted after some steps were done: they are put back.
    fn stopped(&self, journal: Journal) -> Vec<Found> {
        // What cannot be put back is not reported: the run is over and the next one sees it.
        let _ = journal.undo();
        vec![Found::Interrupted]
    }

    fn game(&self, one: &Described) -> Vec<Found> {
        let dirs = match self.install_dirs(one) {
            Ok(dirs) => dirs,
            Err(found) => return vec![found],
        };
        let library = match self.library() {
            Ok(library) => library,
            Err(why) => return vec![fail(&one.unit.blamed, why)],
        };
        let id = &one.id;
        let installed = dirs
            .iter()
            .map(|dir| dir.join(id))
            .find(|game| game.symlink_metadata().is_ok());
        let mut journal = Journal::default();
        let how = match &installed {
            Some(game) => match entry_for_installed(&library, id, game) {
                Ok(Some(entry)) => {
                    return vec![Found::AlreadyInLibrary(format!(
                        "{} ({id}, already in the library as {entry})",
                        one.unit.name
                    ))];
                }
                Ok(None) => "was installed already",
                Err(why) => return vec![fail(&one.unit.blamed, why)],
            },
            None => {
                let first = &dirs[0];
                if !first.is_dir() {
                    return vec![fail(
                        &one.unit.blamed,
                        format!("shadPS4's install dir {} was not found", first.display()),
                    )];
                }
                if let Err(found) = self.move_into(one, &first.join(id), &mut journal) {
                    return found;
                }
                if (self.interrupted)() {
                    return self.stopped(journal);
                }
                "installed"
            }
        };
        match self.entry(one, &library, how, &mut journal) {
            Ok(found) => found,
            Err(why) => self.undone(one, journal, why),
        }
    }

    /// Gives the game its serial file and game list entry, unless a serial file holds its id.
    fn entry(
        &self,
        one: &Described,
        library: &crate::import::library::Library,
        how: &str,
        journal: &mut Journal,
    ) -> Result<Vec<Found>, String> {
        let id = &one.id;
        if let Some(held) = serial_holding(library, id)? {
            return Ok(vec![Found::Imported(format!(
                "{id} {how}; {held} in {} is its entry already",
                library.roms.display()
            ))]);
        }
        let title = self.title_for(one.sfo.title(), id);
        let stem = library.free_stem(&title, &[library.system]);
        let file = library.write_serial(&stem, id, journal)?;
        library.add_entry(&file, &title, BY_SERIAL, journal)?;
        Ok(vec![Found::Imported(format!(
            "{title} ({id}) {how}, as {file} in {}",
            library.roms.display()
        ))])
    }

    fn update(&self, one: &Described) -> Vec<Found> {
        let dirs = match self.install_dirs(one) {
            Ok(dirs) => dirs,
            Err(found) => return vec![found],
        };
        let id = &one.id;
        let update = format!("{id}-UPDATE");
        let holds = |name: &str| {
            dirs.iter()
                .find(|dir| dir.join(name).symlink_metadata().is_ok())
        };
        let game_dir = holds(id);
        let dir = game_dir.or_else(|| holds(&update)).unwrap_or(&dirs[0]);
        let destination = dir.join(&update);
        let missing = if game_dir.is_none() {
            format!("; its game {id} is not installed")
        } else {
            String::new()
        };
        let incoming = one.sfo.version();
        let mut journal = Journal::default();
        let mut replaced = None;
        if destination.symlink_metadata().is_ok() {
            match self.against_installed(one, &destination) {
                Ok(Newer::Yes(installed)) => replaced = Some(installed),
                Ok(Newer::No(installed)) => {
                    return vec![Found::AlreadyInLibrary(format!(
                        "{} ({id}, update {} is not newer than the installed {installed})",
                        one.unit.name,
                        incoming.unwrap_or("?")
                    ))];
                }
                Err(why) => return vec![fail(&one.unit.blamed, why)],
            }
        } else if !dir.is_dir() {
            return vec![fail(
                &one.unit.blamed,
                format!("shadPS4's install dir {} was not found", dir.display()),
            )];
        }
        let version = incoming.unwrap_or("with no version");
        let Some(old) = replaced else {
            if let Err(found) = self.move_into(one, &destination, &mut journal) {
                return found;
            }
            return vec![Found::Imported(format!(
                "update {version} of {id} placed as {update} in {}{missing}",
                dir.display()
            ))];
        };
        // The new folder is brought beside the old first, so what can take long is done before
        // the old one is touched; the two renames that follow are on one drive.
        let staged = dir.join(format!(".{update}.emukeep-new"));
        let _ = fs::remove_dir_all(&staged);
        if let Err(found) = self.move_into(one, &staged, &mut journal) {
            return found;
        }
        let aside = dir.join(free_name(dir, &format!("{update} (replaced {old})")));
        let swapped = fs::rename(&destination, &aside)
            .map(|()| journal.moved(destination.clone(), aside.clone()))
            .and_then(|()| fs::rename(&staged, &destination))
            .map(|()| journal.moved(staged.clone(), destination.clone()));
        if let Err(err) = swapped {
            return self.undone(
                one,
                journal,
                format!("it cannot replace {}: {err}", destination.display()),
            );
        }
        if (self.interrupted)() {
            return self.stopped(journal);
        }
        vec![
            Found::Imported(format!(
                "update {version} of {id} replaced {old} as {update} in {}{missing}",
                dir.display()
            )),
            Found::Superseded {
                path: aside,
                by: format!("update {version}"),
            },
        ]
    }

    /// How the incoming update compares with the one at `installed`: both versions must be
    /// readable, else the installed one is kept and the incoming one fails with the reason.
    fn against_installed(&self, one: &Described, installed: &Path) -> Result<Newer, String> {
        let file = installed.join("sce_sys/param.sfo");
        let theirs = Sfo::read(&file).map_err(|why| {
            format!(
                "the installed update {}'s version cannot be read ({why}): the installed one is kept",
                installed.display()
            )
        })?;
        let (Some(theirs), Some(ours)) = (theirs.version(), one.sfo.version()) else {
            let side = if one.sfo.version().is_none() {
                "this update's param.sfo has no APP_VER"
            } else {
                "the installed update's param.sfo has no APP_VER"
            };
            return Err(format!("{side}: the installed one is kept"));
        };
        match compare(ours, theirs) {
            Ok(Ordering::Greater) => Ok(Newer::Yes(theirs.to_owned())),
            Ok(_) => Ok(Newer::No(theirs.to_owned())),
            Err(why) => Err(format!("{why}: the installed update {theirs} is kept")),
        }
    }

    fn dlc(&self, one: &Described) -> Vec<Found> {
        let addon = match self.shadps4().and_then(|shadps4| shadps4.addon_dir.clone()) {
            Ok(addon) => addon,
            Err(why) => return vec![fail(&one.unit.blamed, why)],
        };
        let label = label_of(&one.sfo, &one.unit.name);
        if !is_label(&label) {
            return vec![fail(
                &one.unit.blamed,
                format!("`{label}` cannot name a folder: its content id has no label"),
            )];
        }
        let id = &one.id;
        let folder = addon.join(id);
        let destination = folder.join(&label);
        if destination.symlink_metadata().is_ok() {
            return vec![Found::AlreadyInLibrary(format!(
                "{} ({id}/{label} is in the addon dir already)",
                one.unit.name
            ))];
        }
        if !addon.is_dir() {
            return vec![fail(
                &one.unit.blamed,
                format!("shadPS4's addon dir {} was not found", addon.display()),
            )];
        }
        let mut journal = Journal::default();
        if !folder.is_dir() {
            if let Err(err) = fs::create_dir(&folder) {
                return vec![fail(
                    &one.unit.blamed,
                    format!("{} cannot be made: {err}", folder.display()),
                )];
            }
            journal.made_dir(folder.clone());
        }
        if let Err(found) = self.move_into(one, &destination, &mut journal) {
            let _ = journal.undo();
            return found;
        }
        vec![Found::Imported(format!(
            "DLC {label} of {id} placed in {}",
            folder.display()
        ))]
    }
}

/// Whether the incoming update is newer than the installed one, which had this version.
enum Newer {
    Yes(String),
    No(String),
}

/// What names a DLC's folder: its `CONTENT_ID` from the 21st character on, else the folder's own
/// name.
fn label_of(sfo: &Sfo, folder_name: &str) -> String {
    sfo.content_id()
        .map(|id| id.chars().skip(20).collect::<String>())
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| folder_name.to_owned())
}

/// Whether `label` can be a folder's name.
fn is_label(label: &str) -> bool {
    !label.is_empty() && label != "." && label != ".." && !label.contains('/')
}
