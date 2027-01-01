use std::path::{Path, PathBuf};

use rustix::fs::{Access, access};

use super::{Check, Machine, Status};
use crate::adapters::AdapterError;
use crate::intent::Intent;

pub trait ImportTools {
    fn importers(&self) -> Vec<String>;
    fn seven_zip(&self) -> Result<(), String>;
    fn notify_send(&self) -> Result<(), String>;
    fn nsz(&self, configured: Option<&Path>) -> Result<PathBuf, String>;
    fn ps3dec(&self) -> Result<PathBuf, String>;
    fn ps4_pkg_tool(&self, configured: Option<&Path>) -> Result<PathBuf, String>;
    fn rpcs3_version(
        &self,
        install: &crate::adapters::Rpcs3Install,
    ) -> Result<crate::adapters::version::Version, String>;
}

pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Option<Vec<Check>> {
    let home = (machine.env)("HOME").map(PathBuf::from).unwrap_or_default();
    let folders: Vec<(String, PathBuf)> = intent
        .watch_folders()
        .into_iter()
        .map(|watch| {
            let folder = watch.path(&home);
            (watch.system, folder)
        })
        .collect();
    if !intent.names_watch_folders() && !folders.iter().any(|(_, folder)| folder.is_dir()) {
        return None;
    }
    let importers = machine.import.importers();
    let mut checks = Vec::new();
    let library = machine.adapters.esde().map(|esde| esde.library());
    for (system, folder) in &folders {
        if !importers.contains(system) {
            checks.push(Check::new(
                format!("import: {system}"),
                Status::Ready,
                "not supported yet: its watch folder is left as it is",
            ));
            continue;
        }
        checks.push(watch_folder(system, folder));
        checks.push(rom_folder(system, library.as_ref()));
        if system == crate::import::switch::SYSTEM {
            checks.extend(super::import_switch::checks(machine, intent, &home));
        }
        if system == crate::import::ps3::SYSTEM {
            checks.extend(super::import_ps3::checks(machine));
        }
        if system == crate::import::ps4::SYSTEM {
            checks.extend(super::import_ps4::checks(machine, intent, &home));
        }
        if system == crate::import::wiiu::SYSTEM {
            checks.extend(super::import_wiiu::checks(machine));
        }
    }
    checks.push(match machine.import.seven_zip() {
        Ok(()) => Check::new("7z", Status::Ready, "found"),
        Err(why) => Check::new(
            "7z",
            Status::Warning,
            format!("{why}: archives will fail, and loose files still import"),
        )
        .fix("install 7-Zip (your distribution's package) to import archives"),
    });
    checks.push(match machine.import.notify_send() {
        Ok(()) => Check::new("notify-send", Status::Ready, "found"),
        Err(why) => Check::new(
            "notify-send",
            Status::Warning,
            format!("{why}: a run says what it did in import.log only"),
        )
        .fix("install libnotify (your distribution's package) for desktop notifications"),
    });
    Some(checks)
}

fn watch_folder(system: &str, folder: &Path) -> Check {
    let name = format!("watch folder: {system}");
    if folder.is_dir() {
        return match access(folder, Access::WRITE_OK) {
            Ok(()) => Check::new(name, Status::Ready, folder.display().to_string()),
            Err(err) => Check::new(
                name,
                Status::Missing,
                format!("{} is not writable: {err}", folder.display()),
            )
            .fix("give your user write access to it"),
        };
    }
    let near = folder.ancestors().find(|ancestor| ancestor.is_dir());
    match near.map(|near| (near, access(near, Access::WRITE_OK))) {
        Some((_, Ok(()))) => Check::new(
            name,
            Status::Ready,
            format!("{} will be created", folder.display()),
        ),
        Some((near, Err(err))) => Check::new(
            name,
            Status::Missing,
            format!(
                "{} cannot be created: {} is not writable: {err}",
                folder.display(),
                near.display()
            ),
        )
        .fix("give your user write access to it, or point [import.watch] at another folder"),
        None => Check::new(
            name,
            Status::Missing,
            format!("{} cannot be created", folder.display()),
        ),
    }
}

fn rom_folder(
    system: &str,
    library: Option<&Result<crate::adapters::EsDeLibrary, AdapterError>>,
) -> Check {
    let name = format!("ES-DE ROM folder: {system}");
    let library = match library {
        Some(Ok(library)) => library,
        Some(Err(AdapterError::NoInstall { .. })) | None => {
            return Check::new(
                name,
                Status::Missing,
                "ES-DE was not found: it has no folder in the home",
            )
            .fix("install ES-DE and run it once");
        }
        Some(Err(err)) => {
            return Check::new(
                name,
                Status::Missing,
                format!("ES-DE's settings cannot be read: {err}"),
            );
        }
    };
    let folder = library
        .systems
        .iter()
        .find(|known| known.name == system)
        .map_or_else(
            || library.roms.join(system),
            |known| library.folder_of(known),
        );
    if !folder.is_dir() {
        return Check::new(
            name,
            Status::Missing,
            format!("{} was not found", folder.display()),
        )
        .fix("set ROMDirectory in ES-DE's settings, or create the folder");
    }
    match access(&folder, Access::WRITE_OK) {
        Ok(()) => Check::new(name, Status::Ready, folder.display().to_string()),
        Err(err) => Check::new(
            name,
            Status::Missing,
            format!("{} is not writable: {err}", folder.display()),
        )
        .fix("give your user write access to it"),
    }
}
