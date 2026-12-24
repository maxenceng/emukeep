//! `emukeep rollback`: the build an emulator had before its last promotion, put back with the
//! config backup taken then. The rollback store is emptied once it is back, so a second rollback
//! refuses rather than putting the same build back again.

use std::fs;

use super::backup::Backup;
use super::installed::Installed;
use super::program::restore_program;
use super::run::UpdateMachine;
use super::steps::Promotable;

/// The record of the build a promotion replaced, in the emulator's rollback folder.
pub(super) const PREVIOUS: &str = "previous.toml";

/// Puts back the previous build of `emulator` and its config backup. What was done, or why
/// nothing was: a running emulator, or no previous build recorded, changes nothing.
pub fn rollback(emulator: &str, machine: &UpdateMachine<'_>) -> Result<String, String> {
    let steps = machine.steps;
    if let Some(why) = steps.running(emulator) {
        return Err(format!("{why}: close it first"));
    }
    let keep = machine.store.rollback(emulator);
    let record = keep.join(PREVIOUS);
    if !record.is_file() {
        return Err(format!(
            "no previous build of {emulator} is recorded: emukeep keeps one only once it has updated {emulator}"
        ));
    }
    let previous = Installed::read_at(&record)?
        .get(emulator)
        .cloned()
        .ok_or_else(|| format!("{}: no build of {emulator} in it", record.display()))?;
    let backup = Backup::at(&keep.join("config"))?;
    let followed = steps.followed(emulator)?;
    let mut installed = Installed::read(machine.store)?;
    match &followed.promotable {
        Promotable::Program { path } => restore_program(path, &keep)?,
        Promotable::Flatpak {
            installation,
            app_ref,
            ..
        } => {
            let commit = previous.commit.as_deref().ok_or_else(|| {
                format!("the previous build of {emulator} has no commit recorded")
            })?;
            machine.flatpak.deploy(*installation, app_ref, commit)?;
        }
    }
    backup.restore().map_err(|why| {
        format!("the previous build of {emulator} is back, and its config is not: {why}")
    })?;
    installed.set(emulator, previous.clone());
    let mut notes = Vec::new();
    if let Err(why) = installed.write(machine.store) {
        notes.push(format!(
            "; the installed record could not be written: {why}"
        ));
    }
    if let Err(err) = fs::remove_dir_all(&keep) {
        notes.push(format!("; {} could not be emptied: {err}", keep.display()));
    }
    Ok(format!(
        "{emulator}: rolled back to {} with the config backup taken from {}{}",
        previous.label(),
        backup.version(),
        notes.concat()
    ))
}
