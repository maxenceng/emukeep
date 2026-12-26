//! A prune run: each target read, judged and, when asked, changed.

use super::judge::{Judged, judge};
use super::outcome::{Report, TargetOutcome};
use super::pins::Pins;
use super::save::{Unsaved, save};
use super::{Admission, Machine, Request};
use crate::adapters::{AdapterError, GameFile};
use crate::apply::{Status, running_refusal};
use crate::intent::{Intent, Target};

/// Prunes the targets `request` names, or all of them. A target that is refused or fails does not
/// stop the others.
pub fn run(intent: &Intent, machine: &Machine<'_>, request: &Request<'_>) -> Report {
    let named = !request.targets.is_empty();
    let mut names: Vec<&str> = if named {
        request.targets.iter().map(String::as_str).collect()
    } else {
        intent.targets().keys().map(String::as_str).collect()
    };
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|name| seen.insert(*name));
    let targets: Vec<TargetOutcome> = names
        .into_iter()
        .map(|name| match intent.targets().get(name) {
            Some(target) => one(intent, machine, request, name, target),
            None => TargetOutcome::new(name, Status::Refused)
                .because(format!("the intent has no target `{name}`")),
        })
        .collect();
    let wrote = targets
        .iter()
        .any(|t| t.status == Status::Written && request.apply);
    Report {
        apply: request.apply,
        backups: wrote.then(|| machine.backups.folder().to_owned()),
        targets,
    }
}

fn one(
    intent: &Intent,
    machine: &Machine<'_>,
    request: &Request<'_>,
    name: &str,
    target: &Target,
) -> TargetOutcome {
    let Some(adapter) = machine.adapters.adapter(name, target) else {
        return TargetOutcome::new(name, Status::Refused)
            .because(format!("emukeep has no adapter for `{name}` yet"));
    };
    let installs = adapter.installs();
    if installs.is_empty() {
        let reason = AdapterError::NoInstall {
            target: name.to_owned(),
        };
        let status = if request.targets.iter().any(|named| named == name) {
            Status::Refused
        } else {
            Status::Skipped
        };
        return TargetOutcome::new(name, status).because(reason.to_string());
    }
    if request.apply {
        let state = adapter.is_running(machine.processes);
        if let Some(reason) = running_refusal(name, state, request.force, "prune") {
            return TargetOutcome::new(name, Status::Refused).because(reason);
        }
    }
    let warnings = match (machine.gate)(name) {
        Admission::Go { warnings } => warnings,
        Admission::Stop { missing } => {
            return TargetOutcome::new(name, Status::Refused).because(missing.join("; "));
        }
    };
    let mut files: Vec<GameFile> = Vec::new();
    let mut warnings = warnings;
    let mut any_files = false;
    for install in &installs {
        match adapter.per_game_files(install) {
            Ok(Some(found)) => {
                any_files = true;
                warnings.extend(found.warnings);
                for file in found.files {
                    // Installs that share a data folder show the same file.
                    if !files.iter().any(|seen| seen.file.path == file.file.path) {
                        files.push(file);
                    }
                }
            }
            Ok(None) => {}
            Err(err) => {
                return TargetOutcome::new(name, Status::Refused)
                    .because(err.to_string())
                    .warned(warnings);
            }
        }
    }
    if !any_files {
        return TargetOutcome::new(name, Status::Skipped)
            .because(format!("{name} has no per-game files"))
            .warned(warnings);
    }
    let pins = Pins::of(intent, machine.catalog, name);
    let mut judged: Vec<Judged> = Vec::new();
    for file in files {
        match judge(file, &pins) {
            Ok(done) => judged.push(done),
            Err(reason) => {
                return TargetOutcome::new(name, Status::Refused)
                    .because(reason)
                    .warned(warnings);
            }
        }
    }
    let mut outcome = TargetOutcome::new(name, Status::Unchanged).warned(warnings);
    if judged.iter().any(|done| done.outcome.changes()) {
        outcome.status = Status::Written;
    }
    if request.apply && outcome.status == Status::Written {
        let changing: Vec<&Judged> = judged.iter().filter(|d| d.outcome.changes()).collect();
        if let Err(unsaved) = save(name, &changing, machine.backups) {
            let (status, reason) = match unsaved {
                Unsaved::Refused(reason) => (Status::Refused, reason),
                Unsaved::Failed(reason) => (Status::Failed, reason),
            };
            outcome.status = status;
            outcome.reason = Some(reason);
        }
    }
    outcome.files = judged
        .into_iter()
        .map(|done| done.outcome)
        .filter(|file| file.is_news())
        .collect();
    outcome
}
