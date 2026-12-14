//! One target of an apply run, from the checks before it to the files after it.

use super::changes;
use super::save::{Unsaved, save};
use super::stage::stage;
use super::{Admission, Machine, Request, Status, TargetOutcome};
use crate::adapters::{AdapterError, RunState};
use crate::intent::{Intent, Target};

/// Applies `intent` to the target `name`, which is `target` in the intent, and says how it ended.
pub(super) fn apply(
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
        // Left out of an apply of everything, a target is not a failure for being absent; asked
        // for by name it is a mistake worth the exit code.
        let status = if request.targets.iter().any(|named| named == name) {
            Status::Refused
        } else {
            Status::Skipped
        };
        return TargetOutcome::new(name, status).because(reason.to_string());
    }
    match adapter.is_running(machine.processes) {
        RunState::Running => {
            return TargetOutcome::new(name, Status::Refused).because(format!(
                "{name} is running: close it first, as it would overwrite what apply writes when it exits"
            ));
        }
        RunState::CannotList if !request.force => {
            return TargetOutcome::new(name, Status::Refused).because(format!(
                "whether {name} runs is not known, as the running processes could not be listed: close it, then run again with --force"
            ));
        }
        RunState::NotRunning | RunState::Undeclared | RunState::CannotList => {}
    }
    let mut warnings = match (machine.gate)(name) {
        Admission::Go { warnings } => warnings,
        Admission::Stop { missing } => {
            return TargetOutcome::new(name, Status::Refused).because(missing.join("; "));
        }
    };
    let staged = match stage(adapter.as_ref(), intent, name, installs) {
        Ok(staged) => staged,
        Err(reason) => {
            return TargetOutcome::new(name, Status::Refused)
                .because(reason)
                .warning(warnings);
        }
    };
    warnings.extend(staged.warnings.iter().cloned());
    if staged.is_empty() {
        return TargetOutcome::new(name, Status::Unchanged).warning(warnings);
    }
    let changes = match changes::of(adapter.as_ref(), &staged) {
        Ok(changes) => changes,
        // Nothing is written yet, so this is a refusal and not a failure to put back.
        Err(reason) => {
            return TargetOutcome::new(name, Status::Refused)
                .because(reason)
                .warning(warnings);
        }
    };
    let outcome = TargetOutcome::new(name, Status::Written)
        .warning(warnings)
        .changing(changes);
    if request.dry_run {
        return outcome;
    }
    match save(adapter.as_ref(), &staged, &intent.files_dir()) {
        Ok(()) => outcome,
        // Nothing was written, so the changes listed are not made either.
        Err(Unsaved::Refused(reason)) => TargetOutcome {
            status: Status::Refused,
            reason: Some(reason),
            changes: Vec::new(),
            ..outcome
        },
        Err(Unsaved::Failed(reason)) => TargetOutcome {
            status: Status::Failed,
            reason: Some(reason),
            ..outcome
        },
    }
}
