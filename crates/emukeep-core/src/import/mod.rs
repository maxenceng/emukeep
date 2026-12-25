//! The import context: `merge-discs` today, `import` later.

mod entries;
pub mod library;
mod media;
mod merge;
mod name;
mod numbered;
pub mod pass;
mod place;
pub mod ps3;
pub mod ps4;
mod repair;
mod report;
mod saves;
mod scan;
mod set;
mod sfo;
mod sheets;
mod steps;
pub mod switch;
mod system;
mod tool;
pub mod trash;
mod undo;
mod verdict;
mod watch_units;
pub mod wiiu;

pub use name::{DiscName, DiscTag, without_disc_tag};
pub use report::{Kind, Outcome, Report, SystemReport, text};
pub use set::{Disc, DiscSet, Grouping, UncertainSet, group};
pub use verdict::Verdict;
pub use watch_units::install_watch;

use std::path::Path;

use crate::adapters::{AdapterError, AdapterRegistry, ProcessList, running_refusal};
use crate::intent::Intent;

/// What a run reads of the machine.
pub struct Machine<'a> {
    pub registry: &'a AdapterRegistry,
    /// What runs, so ES-DE and the emulators of the sets are not touched while they do.
    pub processes: &'a dyn ProcessList,
    /// Asked before each set: a run that is interrupted puts the set it is in back and goes no
    /// further.
    pub interrupted: &'a dyn Fn() -> bool,
}

/// What `merge-discs` was asked.
pub struct Request<'a> {
    /// List what would change and write nothing.
    pub dry_run: bool,
    /// Go on when the running processes cannot be listed, so whether ES-DE or an emulator runs is
    /// not known. What is known to run is refused all the same.
    pub force: bool,
    /// Where the copies of RetroArch's saves are kept before they are renamed.
    pub backups: &'a Path,
}

/// Merges the discs of every ES-DE system whose list and emulator read `.m3u`, and puts right what
/// an earlier tool left. Writes nothing on a dry run. The same call is what `import` makes after
/// each pass.
pub fn merge_discs(intent: &Intent, machine: &Machine<'_>, request: &Request<'_>) -> Report {
    let esde = machine.registry.esde();
    if let Some(why) = running_refusal(
        "ES-DE",
        crate::adapters::Adapter::is_running(&esde, machine.processes),
        request.force,
        "merge-discs",
    ) {
        return Report::refused(why);
    }
    let library = match esde.library() {
        Ok(library) => library,
        Err(AdapterError::NoInstall { .. }) => {
            return Report::refused("ES-DE was not found: it has no folder in the home");
        }
        Err(err) => return Report::refused(format!("ES-DE's settings cannot be read: {err}")),
    };
    if !library.roms.is_dir() {
        return Report::refused(format!(
            "ES-DE's ROM folder {} was not found",
            library.roms.display()
        ));
    }
    let mut report = Report {
        dry_run: request.dry_run,
        ..Report::default()
    };
    for system in &library.systems {
        if !library.folder_of(system).is_dir() {
            continue;
        }
        if (machine.interrupted)() {
            report.interrupted = true;
            break;
        }
        report.systems.push(
            system::System {
                intent,
                machine,
                request,
                library: &library,
                system,
            }
            .run(),
        );
    }
    report.interrupted |= (machine.interrupted)();
    report
}

/// How `merge-discs` sees one ES-DE system: its active emulator and whether its sets merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Survey {
    pub system: String,
    /// The label of the emulator ES-DE starts the system's games with.
    pub emulator: Option<String>,
    pub verdict: Result<Verdict, String>,
}

/// Every ES-DE system whose ROM folder exists, with its active emulator and verdict.
pub fn survey(library: &crate::adapters::EsDeLibrary) -> Vec<Survey> {
    library
        .systems
        .iter()
        .filter(|system| library.folder_of(system).is_dir())
        .map(|system| {
            let path = library.gamelist_of(system);
            let list = match std::fs::read_to_string(&path) {
                Ok(text) => Ok(Some(text)),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(err) => Err(format!("{} cannot be read: {err}", path.display())),
            };
            let found = list.and_then(|list| system::verdict_of(library, system, list.as_deref()));
            Survey {
                system: system.name.clone(),
                emulator: found
                    .as_ref()
                    .ok()
                    .and_then(|(_, active)| active.as_ref().map(|a| a.label.clone())),
                verdict: found.map(|(verdict, _)| verdict),
            }
        })
        .collect()
}
