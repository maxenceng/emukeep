//! PSN packages, installed by the user's RPCS3 with `--headless --installpkg <package>`, and
//! licences on their own.
//!
//! The licences (`.rap`) and `.edat` files of a package's item are copied into
//! `dev_hdd0/home/00000001/exdata/` first, as RPCS3 does with those of a folder it is handed.
//! RPCS3 is then handed the package itself: handed a folder it installs every package in it, and
//! a folder of only this one would mean a copy of the package wherever hard links are not to be had
//! (an exFAT SD card). It installs into `dev_hdd0/game/<title id>/`. Its exit says nothing: build
//! 19759 aborts as it closes (exit 134) whether or not the install worked, so what it did is judged
//! on disk, and what went wrong is read from its log.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::library::BY_SERIAL;
use super::pkg::{self, Content};
use super::{Job, fail, name_of};
use crate::import::pass::Found;
use crate::import::sfo::Sfo;
use crate::import::tool::{self, Ran};
use crate::import::undo::Journal;

/// The smallest licence RPCS3 copies: it refuses files under 16 bytes.
const LICENCE_SIZE: u64 = 0x10;

/// Where RPCS3 keeps the licences of its first user, under `dev_hdd0`.
const EXDATA: &str = "home/00000001/exdata";

impl Job<'_> {
    /// A licence with no package beside it: copied into `exdata`, where RPCS3 reads it.
    pub(super) fn licence(&self, licence: &Path) -> Vec<Found> {
        let name = name_of(licence);
        let size = match fs::metadata(licence) {
            Ok(meta) => meta.len(),
            Err(err) => return vec![fail(licence, format!("it cannot be read: {err}"))],
        };
        if size < LICENCE_SIZE {
            return vec![fail(
                licence,
                format!("a licence is at least 16 bytes and this one is {size}"),
            )];
        }
        let exdata = match self.dev_hdd0() {
            Ok(hdd0) => hdd0.join(EXDATA),
            Err(why) => return vec![fail(licence, why)],
        };
        match to_exdata(licence, &exdata) {
            Ok(Copied::New) => vec![Found::Imported(format!(
                "licence {name} copied to {}",
                exdata.display()
            ))],
            Ok(Copied::Held) => vec![Found::AlreadyInLibrary(format!(
                "{name} (already in RPCS3's licences)"
            ))],
            Err(why) => vec![fail(licence, why)],
        }
    }

    /// A package, with every licence and `.edat` of the tree.
    pub(super) fn package(
        &self,
        package: &Path,
        licences: &[PathBuf],
        edats: &[PathBuf],
    ) -> Vec<Found> {
        let header = match pkg::read(package) {
            Ok(header) => header,
            Err(why) => return vec![fail(package, why)],
        };
        let rpcs3 = match self.rpcs3() {
            Ok(rpcs3) => rpcs3,
            Err(why) => return vec![fail(package, why)],
        };
        let hdd0 = match self.dev_hdd0() {
            Ok(hdd0) => hdd0,
            Err(why) => return vec![fail(package, why)],
        };
        let id = header.title_id.clone();
        let game = hdd0.join("game").join(&id);
        let base = matches!(header.content, Some(Content::Game) | None);
        if base && game.join("USRDIR/EBOOT.BIN").is_file() {
            return self.installed_already(package, &id, &game);
        }
        let existed = game.exists();
        let exdata = hdd0.join(EXDATA);
        let licences_before = listing(&exdata);
        let started = SystemTime::now();
        let take_back = || {
            if !existed {
                let _ = fs::remove_dir_all(&game);
            }
            for licence in listing(&exdata) {
                if !licences_before.contains(&licence) {
                    let _ = fs::remove_file(&licence);
                }
            }
        };
        if let Err((file, why)) = handed_files(licences, edats, &exdata) {
            take_back();
            return vec![fail(file, why)];
        }
        let ran = tool::output(
            rpcs3.install.install_command(package),
            "RPCS3",
            self.importer.options.waits.install,
            self.interrupted,
        );
        match ran {
            Ok(_) | Err(Ran::Done) => {}
            Err(Ran::Interrupted) => {
                take_back();
                return vec![Found::Interrupted];
            }
            Err(Ran::Failed(why)) => {
                take_back();
                return vec![fail(package, why)];
            }
        }
        let installed = game.join("PARAM.SFO").is_file()
            && written_since(&game, started)
            && (!base || game.join("USRDIR/EBOOT.BIN").is_file());
        if !installed {
            take_back();
            let log = rpcs3.install.log();
            let said = last_error(&log).map_or_else(String::new, |line| format!(": {line}"));
            return vec![fail(
                package,
                format!(
                    "RPCS3 installed nothing into {}{said} (its install log is {})",
                    game.display(),
                    log.display()
                ),
            )];
        }
        let sfo = Sfo::read(&game.join("PARAM.SFO")).ok();
        if !base {
            let what = match sfo.as_ref().filter(|sfo| sfo.category() == Some("GD")) {
                Some(sfo) => format!(
                    "installed update {} of {id} into RPCS3",
                    sfo.version().unwrap_or("?")
                ),
                None => format!("installed {} for {id} into RPCS3", header.content_id),
            };
            return vec![Found::Imported(what)];
        }
        let licensed = exdata.join(format!("{}.rap", header.content_id)).is_file();
        let mut found = self.serial_entry(package, &id, sfo.as_ref(), "installed into RPCS3");
        if !licensed && let Some(Found::Imported(what)) = found.first_mut() {
            what.push_str("; no licence (.rap) was found, which a free game does not need");
        }
        found
    }

    /// A game RPCS3 already holds: skipped when ES-DE lists it, else given only its entry.
    fn installed_already(&self, package: &Path, id: &str, game: &Path) -> Vec<Found> {
        let library = match self.library() {
            Ok(library) => library,
            Err(why) => return vec![fail(package, why)],
        };
        match super::library::entry_for_installed(&library, id, game) {
            Ok(Some(entry)) => vec![Found::AlreadyInLibrary(format!(
                "{} (already in the library as {})",
                name_of(package),
                entry.name
            ))],
            Ok(None) => {
                let sfo = Sfo::read(&game.join("PARAM.SFO")).ok();
                self.serial_entry(package, id, sfo.as_ref(), "was in RPCS3 already")
            }
            Err(why) => vec![fail(package, why)],
        }
    }

    /// Gives the game `id`, installed into RPCS3, its serial file and game list entry. `how` says
    /// how it came to be in RPCS3.
    pub(super) fn serial_entry(
        &self,
        source: &Path,
        id: &str,
        sfo: Option<&Sfo>,
        how: &str,
    ) -> Vec<Found> {
        let library = match self.library() {
            Ok(library) => library,
            Err(why) => return vec![fail(source, format!("{how}, but {why}"))],
        };
        let title = self.title_for(sfo.and_then(Sfo::title), id);
        let stem = library.free_stem(&title, &["ps3"]);
        let mut journal = Journal::default();
        let written = library
            .write_serial(&stem, id, &mut journal)
            .and_then(|file| {
                library
                    .add_entry(&file, &title, BY_SERIAL, &mut journal)
                    .map(|()| file)
            });
        match written {
            Ok(file) => vec![Found::Imported(format!(
                "{title} ({id}) {how}, as {file} in {}",
                library.roms.display()
            ))],
            Err(why) => {
                let mut reason = format!("{how}, but {why}");
                for problem in journal.undo() {
                    reason.push_str("; ");
                    reason.push_str(&problem);
                }
                vec![fail(source, reason)]
            }
        }
    }
}

/// How a file came to be in `exdata`.
enum Copied {
    New,
    /// The same bytes were there already.
    Held,
}

/// Copies `file` into `exdata` under its own name, whole or not at all. A different file of that
/// name there is refused, as nothing would put it back.
fn to_exdata(file: &Path, exdata: &Path) -> Result<Copied, String> {
    let name = name_of(file);
    let target = exdata.join(&name);
    let bytes = fs::read(file).map_err(|err| format!("{name} cannot be read: {err}"))?;
    match fs::read(&target) {
        Ok(held) if held == bytes => return Ok(Copied::Held),
        Ok(_) => {
            return Err(format!(
                "a different file of that name is at {}",
                target.display()
            ));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("{} cannot be read: {err}", target.display())),
    }
    let partial = exdata.join(format!(".{name}.emukeep-partial"));
    let copied = fs::create_dir_all(exdata)
        .and_then(|()| fs::write(&partial, &bytes))
        .and_then(|()| fs::rename(&partial, &target));
    if let Err(err) = copied {
        let _ = fs::remove_file(&partial);
        return Err(format!(
            "{name} cannot be copied to {}: {err}",
            exdata.display()
        ));
    }
    Ok(Copied::New)
}

/// Copies a package's licences and `.edat` files into `exdata`, as RPCS3 does with those of a
/// folder it is handed: a licence under 16 bytes is left, as RPCS3 leaves it. The file that could
/// not be copied, and why.
fn handed_files<'a>(
    licences: &'a [PathBuf],
    edats: &'a [PathBuf],
    exdata: &Path,
) -> Result<(), (&'a Path, String)> {
    for licence in licences {
        if fs::metadata(licence).is_ok_and(|meta| meta.len() < LICENCE_SIZE) {
            continue;
        }
        to_exdata(licence, exdata).map_err(|why| (licence.as_path(), why))?;
    }
    for edat in edats {
        to_exdata(edat, exdata).map_err(|why| (edat.as_path(), why))?;
    }
    Ok(())
}

/// The files in `folder`, none when it cannot be read.
fn listing(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// Whether anything under `folder` was written at `since` or after. A file system keeps times to
/// within a second or two, so a second is allowed.
fn written_since(folder: &Path, since: SystemTime) -> bool {
    let since = since - Duration::from_secs(1);
    let mut pending = vec![folder.to_owned()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.modified().is_ok_and(|at| at >= since) {
                return true;
            }
        }
    }
    false
}

/// The last error RPCS3 logged (`·E` or `·F`), without its time.
fn last_error(log: &Path) -> Option<String> {
    let text = fs::read_to_string(log).ok()?;
    text.lines().rev().find_map(|line| {
        let rest = line
            .strip_prefix("·E ")
            .or_else(|| line.strip_prefix("·F "))?;
        // `0:00:00.060305 PKG: PKG file size mismatch`: the time goes.
        let (_, said) = rest.split_once(' ')?;
        Some(said.trim().to_owned())
    })
}
