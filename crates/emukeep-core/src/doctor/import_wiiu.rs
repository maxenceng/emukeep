//! The checks of `import` that are about Wii U files: Cemu's MLC, where decrypted folders are
//! installed, Cemu's game path, where NUS dumps go, and whether ES-DE's `wiiu` system lists
//! `.wiiu`, which a base game's entry needs.
//!
//! All are warnings: without one, only what needs it fails (a folder, a dump, a base game) and
//! the import of image files and of every other system goes on.

use std::path::Path;

use rustix::fs::{Access, access};

use super::{Check, Machine, Status};
use crate::import::wiiu::{BY_TITLE_ID, ENTRY_EXTENSION, Facts, facts_of};

pub(super) fn checks(machine: &Machine<'_>) -> Vec<Check> {
    let facts = facts_of(
        machine.adapters.esde().as_ref(),
        machine.adapters.cemu().as_ref(),
    );
    vec![mlc(&facts), game_path(&facts), entry_extension(&facts)]
}

/// A folder that is there and writable, or what is wrong with it.
fn usable(what: &str, dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!(
            "{what} {} was not found: is its drive connected?",
            dir.display()
        ));
    }
    access(dir, Access::WRITE_OK)
        .map_err(|err| format!("{what} {} is not writable: {err}", dir.display()))
}

fn mlc(facts: &Facts) -> Check {
    let name = "Cemu MLC";
    let result = match &facts.cemu {
        Ok(cemu) => usable("Cemu's MLC", &cemu.mlc).map(|()| cemu.mlc.display().to_string()),
        Err(why) => Err(why.clone()),
    };
    match result {
        Ok(folder) => Check::new(name, Status::Ready, folder),
        Err(why) => Check::new(
            name,
            Status::Warning,
            format!("{why}: decrypted folders will fail, and image files still import"),
        )
        .fix("install Cemu and run it once, and give your user write access to its mlc_path (Options, General settings, MLC path)"),
    }
}

fn game_path(facts: &Facts) -> Check {
    let name = "Cemu game path";
    let result = match &facts.cemu {
        Ok(cemu) => match &cemu.game_path {
            Ok(path) => usable("Cemu's game path", path).map(|()| path.display().to_string()),
            Err(why) => Err(why.clone()),
        },
        Err(why) => Err(why.clone()),
    };
    match result {
        Ok(folder) => Check::new(name, Status::Ready, folder),
        Err(why) => Check::new(
            name,
            Status::Warning,
            format!("{why}: NUS dumps will fail, and the other Wii U files still import"),
        )
        .fix("add a game path in Cemu (Options, General settings, Game paths), and give your user write access to it"),
    }
}

fn entry_extension(facts: &Facts) -> Check {
    let name = format!("ES-DE extension: {ENTRY_EXTENSION}");
    match facts.missing_entry_support() {
        Some(why) => Check::new(
            name,
            Status::Warning,
            format!("{why}: base games will fail, and updates, DLC and images still import"),
        )
        .fix(format!(
            "place a wiiu system that lists {ENTRY_EXTENSION} and has a \"{BY_TITLE_ID}\" command in {}: docs/examples/es-de has one",
            crate::adapters::CUSTOM_SYSTEMS_FILE
        )),
        None => Check::new(
            name,
            Status::Ready,
            format!("ES-DE's wiiu system lists {ENTRY_EXTENSION} and has \"{BY_TITLE_ID}\""),
        ),
    }
}
