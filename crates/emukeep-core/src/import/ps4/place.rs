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

pub(super) struct Unit {
    pub folder: PathBuf,
    pub blamed: PathBuf,
    pub name: String,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Game,
    Update,
    Dlc,
}

pub(super) struct Described {
    pub unit: Unit,
    pub sfo: Sfo,
    pub id: String,
    pub kind: Kind,
}

impl Job<'_> {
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

    pub(super) fn place(&self, one: &Described) -> Vec<Found> {
        match one.kind {
            Kind::Game => self.game(one),
            Kind::Update => self.update(one),
            Kind::Dlc => self.dlc(one),
        }
    }

    fn install_dirs(&self, one: &Described) -> Result<Vec<PathBuf>, Found> {
        self.shadps4()
            .and_then(|shadps4| shadps4.install_dirs.clone())
            .map_err(|why| fail(&one.unit.blamed, why))
    }

    fn move_into(
        &self,
        one: &Described,
        destination: &Path,
        journal: &mut Journal,
    ) -> Result<(), Vec<Found>> {
        match move_folder(&one.unit.folder, destination, self.interrupted) {
            Moved::Done(left) => {
                self.left.borrow_mut().extend(left);
                journal.moved(one.unit.folder.clone(), destination.to_owned());
                Ok(())
            }
            Moved::Interrupted => Err(vec![Found::Interrupted]),
            Moved::Failed(why) => Err(vec![fail(&one.unit.blamed, why)]),
        }
    }

    fn undone(&self, one: &Described, journal: Journal, why: String) -> Vec<Found> {
        let mut reason = why;
        for problem in journal.undo() {
            reason.push_str("; ");
            reason.push_str(&problem);
        }
        vec![fail(&one.unit.blamed, reason)]
    }

    fn stopped(&self, journal: Journal) -> Vec<Found> {
        self.left.borrow_mut().extend(journal.undo());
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
            self.left.borrow_mut().extend(journal.undo());
            return found;
        }
        vec![Found::Imported(format!(
            "DLC {label} of {id} placed in {}",
            folder.display()
        ))]
    }
}

enum Newer {
    Yes(String),
    No(String),
}

fn label_of(sfo: &Sfo, folder_name: &str) -> String {
    sfo.content_id()
        .map(|id| id.chars().skip(20).collect::<String>())
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| folder_name.to_owned())
}

fn is_label(label: &str) -> bool {
    !label.is_empty() && label != "." && label != ".." && !label.contains('/')
}
