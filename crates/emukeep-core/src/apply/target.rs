//! One target of an apply run, from the checks before it to the files after it.

use super::changes;
use super::first_run::{self, Pending};
use super::layouts::{self, Planned};
use super::running_refusal;
use super::save::{Unsaved, save};
use super::stage::stage;
use super::{Admission, Change, Machine, Request, Status, TargetOutcome};
use crate::adapters::AdapterError;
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
    let state = adapter.is_running(machine.processes);
    if let Some(reason) = running_refusal(name, state, request.force, "apply") {
        return TargetOutcome::new(name, Status::Refused).because(reason);
    }
    let mut warnings = match (machine.gate)(name) {
        Admission::Go { warnings } => warnings,
        Admission::Stop { missing } => {
            return TargetOutcome::new(name, Status::Refused).because(missing.join("; "));
        }
    };
    let pending = first_run::needed(
        adapter.as_ref(),
        intent,
        name,
        &installs,
        request.display,
        &|install| {
            // A plan that is refused is staging's to say.
            !matches!(
                layouts::plan(machine.layouts, intent, name, adapter.as_ref(), install),
                Ok(Planned::Nothing | Planned::Skipped(_))
            )
        },
    );
    let started = configs(&pending);
    let installs = if pending.is_empty() {
        installs
    } else {
        let missing: Vec<_> = pending.iter().flat_map(Pending::paths).collect();
        let refuse = |why: String| {
            TargetOutcome::new(name, Status::Refused)
                .because(first_run::refusal(name, &missing, &why))
        };
        if request.dry_run {
            // Nothing to stage: the config it would be staged in is not there.
            let cannot = pending
                .iter()
                .find_map(|one| first_run::how(adapter.as_ref(), &one.install).err());
            return match cannot {
                Some(why) => refuse(why),
                None => TargetOutcome::new(name, Status::Written).changing(started),
            }
            .warning(warnings);
        }
        if let Err(why) = first_run::run(machine.first_run, adapter.as_ref(), &pending) {
            return refuse(why).warning(warnings);
        }
        // What the run wrote may say where the target keeps its files.
        adapter.installs()
    };
    let staged = match stage(
        adapter.as_ref(),
        intent,
        machine.layouts,
        request.display,
        name,
        installs,
    ) {
        Ok(staged) => staged,
        Err(reason) => {
            return TargetOutcome::new(name, Status::Refused)
                .because(reason)
                .warning(warnings)
                .changing(started);
        }
    };
    warnings.extend(staged.warnings.iter().cloned());
    if staged.is_empty() {
        let status = if started.is_empty() {
            Status::Unchanged
        } else {
            Status::Written
        };
        return TargetOutcome::new(name, status)
            .warning(warnings)
            .changing(started);
    }
    let changes = match changes::of(adapter.as_ref(), &staged) {
        Ok(changes) => changes,
        // Nothing is written yet, so this is a refusal and not a failure to put back.
        Err(reason) => {
            return TargetOutcome::new(name, Status::Refused)
                .because(reason)
                .warning(warnings)
                .changing(started);
        }
    };
    let changes = started.iter().cloned().chain(changes).collect();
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
            changes: started,
            ..outcome
        },
        Err(Unsaved::Failed(reason)) => TargetOutcome {
            status: Status::Failed,
            reason: Some(reason),
            ..outcome
        },
    }
}

/// The change each first run makes: the config files it creates.
fn configs(pending: &[Pending]) -> Vec<Change> {
    pending
        .iter()
        .flat_map(Pending::paths)
        .map(|path| Change::FirstRun { path })
        .collect()
}
