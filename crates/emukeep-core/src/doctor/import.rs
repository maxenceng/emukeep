//! The checks of `import`: each watch folder there or makeable, ES-DE's ROM folder of each watched
//! system writable, `7z` and `notify-send` found, what Switch files need (`nsz`, Eden's keys and
//! content folder), what PS3 files need (RPCS3, PS3Dec), what PS4 files need (shadPS4,
//! `ps4-pkg-tool`), what Wii U files need (Cemu's MLC and game path), and the systems nothing imports yet.

use std::path::{Path, PathBuf};

use rustix::fs::{Access, access};

use super::{Check, Machine, Status};
use crate::adapters::AdapterError;
use crate::intent::Intent;

/// What the machine has for `import`, asked when the checks run.
pub trait ImportTools {
    /// The systems that have an importer.
    fn importers(&self) -> Vec<String>;
    /// Whether `7z` is on `PATH`; the reason when it is not.
    fn seven_zip(&self) -> Result<(), String>;
    /// Whether `notify-send` is installed; the reason when it is not.
    fn notify_send(&self) -> Result<(), String>;
    /// Where `nsz` is: the program the intent names (`[import.tools] nsz`) when it does, else
    /// the one on `PATH`. The reason when there is none.
    fn nsz(&self, configured: Option<&Path>) -> Result<PathBuf, String>;
    /// Where PS3Dec is on `PATH`; the reason when it is not.
    fn ps3dec(&self) -> Result<PathBuf, String>;
    /// Where `ps4-pkg-tool` is: the program the intent names (`[import.tools] ps4-pkg-tool`) when
    /// it does, else the one on `PATH`. The reason when there is none.
    fn ps4_pkg_tool(&self, configured: Option<&Path>) -> Result<PathBuf, String>;
    /// The version of an RPCS3 install, read by running it as `import` does. No default: a
    /// test double that forgot it would start the program.
    fn rpcs3_version(
        &self,
        install: &crate::adapters::Rpcs3Install,
    ) -> Result<crate::adapters::version::Version, String>;
}

/// `None` when nothing says the feature is used: the intent lists no `[import.watch]` and none of
/// the default watch folders is there.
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

/// A watch folder that is there and writable, or that can be made.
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

/// ES-DE's ROM folder of the system, where an importer puts games: there and writable.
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
