//! Game folders: a game laid out as on the drive (`PARAM.SFO` and `USRDIR/`) is moved into
//! `dev_hdd0/game/<serial>/`, as RPCS3 would install it; a disc folder (`PS3_GAME/`) is moved into
//! ES-DE's `ps3` folder as `<Title>.ps3/`, which ES-DE starts as a folder.

use std::path::Path;

use super::library::BY_FOLDER;
use super::{Job, fail, name_of};
use crate::adapters::{Serial, SerialForm};
use crate::import::pass::Found;
use crate::import::place::{Moved, move_folder};
use crate::import::sfo::Sfo;
use crate::import::undo::Journal;

/// What a decrypted `EBOOT.BIN` starts with.
pub(super) const DECRYPTED: &[u8; 4] = b"SCE\0";

impl Job<'_> {
    /// A game laid out as on the drive.
    pub(super) fn drive_game(&self, folder: &Path) -> Vec<Found> {
        let sfo = match Sfo::read(&folder.join("PARAM.SFO")) {
            Ok(sfo) => sfo,
            Err(why) => return vec![fail(folder, why)],
        };
        let Some(id) = sfo
            .title_id()
            .map(str::to_owned)
            .filter(|id| Serial::parse(SerialForm::Ps3, id).is_some())
        else {
            return vec![fail(folder, "its PARAM.SFO has no serial (TITLE_ID)")];
        };
        let hdd0 = match self.dev_hdd0() {
            Ok(hdd0) => hdd0,
            Err(why) => return vec![fail(folder, why)],
        };
        let game = hdd0.join("game").join(&id);
        let base = sfo.category() == Some("HG");
        if base && game.join("USRDIR/EBOOT.BIN").is_file() {
            let library = match self.library() {
                Ok(library) => library,
                Err(why) => return vec![fail(folder, why)],
            };
            return match super::library::entry_for_installed(&library, &id, &game) {
                Ok(Some(entry)) => vec![Found::AlreadyInLibrary(format!(
                    "{} (already in the library as {})",
                    name_of(folder),
                    entry.name
                ))],
                Ok(None) => self.serial_entry(folder, &id, Some(&sfo), "was in RPCS3 already"),
                Err(why) => vec![fail(folder, why)],
            };
        }
        if game.symlink_metadata().is_ok() {
            return vec![fail(
                folder,
                format!("a different folder is already at {}", game.display()),
            )];
        }
        if let Err(err) = std::fs::create_dir_all(hdd0.join("game")) {
            return vec![fail(
                folder,
                format!("{} cannot be made: {err}", hdd0.display()),
            )];
        }
        match move_folder(folder, &game, self.interrupted) {
            Moved::Done => {}
            Moved::Interrupted => return vec![Found::Interrupted],
            Moved::Failed(why) => return vec![fail(folder, why)],
        }
        if base {
            let found = self.serial_entry(&game, &id, Some(&sfo), "moved into RPCS3");
            if matches!(found.first(), Some(Found::Failed { .. })) {
                // The entry could not be written: the game goes back, and the reason is the
                // download's.
                let back = move_folder(&game, folder, &|| false);
                return found
                    .into_iter()
                    .map(|one| match one {
                        Found::Failed { reason, .. } => fail(
                            folder,
                            match &back {
                                Moved::Done => reason,
                                Moved::Failed(why) => format!("{reason}; and {why}"),
                                Moved::Interrupted => reason,
                            },
                        ),
                        other => other,
                    })
                    .collect();
            }
            return found;
        }
        vec![Found::Imported(format!(
            "{} ({id}, {}) moved into RPCS3's {}",
            name_of(folder),
            sfo.category().unwrap_or("game data"),
            game.display()
        ))]
    }

    /// A disc folder.
    pub(super) fn disc_folder(&self, folder: &Path) -> Vec<Found> {
        match self.place_disc_folder(folder, None) {
            Ok(found) => found,
            Err(found) => found,
        }
    }

    /// Moves the disc folder `folder` into ES-DE's `ps3` folder and lists it. `source` is the
    /// download it came from when it was extracted from an image, which is what fails then.
    pub(super) fn place_disc_folder(
        &self,
        folder: &Path,
        source: Option<(&Path, &str)>,
    ) -> Result<Vec<Found>, Vec<Found>> {
        let (blamed, how) = source.unwrap_or((folder, ""));
        let sfo =
            Sfo::read(&folder.join("PS3_GAME/PARAM.SFO")).map_err(|why| vec![fail(blamed, why)])?;
        match std::fs::read(folder.join("PS3_GAME/USRDIR/EBOOT.BIN")) {
            Ok(bytes) if bytes.starts_with(DECRYPTED) => {}
            Ok(_) => {
                return Err(vec![fail(
                    blamed,
                    "its PS3_GAME/USRDIR/EBOOT.BIN is still encrypted: decrypt the dump first (PS3Dec with its .dkey)",
                )]);
            }
            Err(err) => {
                return Err(vec![fail(
                    blamed,
                    format!("its PS3_GAME/USRDIR/EBOOT.BIN cannot be read: {err}"),
                )]);
            }
        }
        let library = self.library().map_err(|why| vec![fail(blamed, why)])?;
        if let Some(id) = sfo.title_id() {
            match super::library::entry_for(&library, id) {
                Ok(Some(entry)) => {
                    return Ok(vec![Found::AlreadyInLibrary(format!(
                        "{} ({id}, already in the library as {})",
                        name_of(blamed),
                        entry.name
                    ))]);
                }
                Ok(None) => {}
                Err(why) => return Err(vec![fail(blamed, why)]),
            }
        }
        let fallback = name_of(blamed);
        let title = self.title_for(sfo.title(), fallback.trim_end_matches(".iso"));
        let stem = library.free_stem(&title, &["ps3"]);
        let file = format!("{stem}.ps3");
        let destination = library.roms.join(&file);
        match move_folder(folder, &destination, self.interrupted) {
            Moved::Done => {}
            Moved::Interrupted => return Err(vec![Found::Interrupted]),
            Moved::Failed(why) => return Err(vec![fail(blamed, why)]),
        }
        let mut journal = Journal::default();
        journal.moved(folder.to_owned(), destination.clone());
        if let Err(why) = library.add_entry(&file, &title, BY_FOLDER, &mut journal) {
            let mut reason = why;
            for problem in journal.undo() {
                reason.push_str("; ");
                reason.push_str(&problem);
            }
            return Err(vec![fail(blamed, reason)]);
        }
        Ok(vec![Found::Imported(format!(
            "{title} ({}) placed as {file} in {}{how}",
            sfo.title_id().unwrap_or("no serial"),
            library.roms.display()
        ))])
    }
}
