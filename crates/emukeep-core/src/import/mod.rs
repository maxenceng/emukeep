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
mod swap;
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

pub struct Machine<'a> {
    pub registry: &'a AdapterRegistry,
    pub processes: &'a dyn ProcessList,
    pub interrupted: &'a dyn Fn() -> bool,
}

pub struct Request<'a> {
    pub dry_run: bool,
    pub force: bool,
    pub backups: &'a Path,
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Survey {
    pub system: String,
    pub emulator: Option<String>,
    pub verdict: Result<Verdict, String>,
}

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
