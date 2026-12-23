//! `emukeep pads`: every pad binding of the targets, judged against the pads connected now, and
//! with `--fix` rewritten.
//!
//! This crate is where the adapters and `controllers` meet: an adapter lists the bindings and
//! says the id it writes for a pad; `controllers` says which binding is ok, drifted or stale and
//! which pad a fix points at. Neither names the other's types.

mod fix;
mod inspect;
mod model;
mod render;

use std::collections::BTreeMap;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host, Install, ProcessList};
use emukeep_core::controllers::Resolver;
use emukeep_core::doctor::{self, Feature, Targets};
use emukeep_core::intent::{Target, TargetKind};

pub use fix::automap_refusal;
pub use model::{AutoMapState, AutoMapView, Report, Request};
pub use render::text;

/// What the doctor's checks of `pads` say of one target: the warnings to print, or the missing
/// checks that stop it.
pub type Gate = Result<Vec<String>, Vec<String>>;

/// The doctor's checks of `pads` for one target, as `pads` and the drift fix of `launch` both
/// take them.
pub fn gate(report: &doctor::Report, name: &str) -> Gate {
    let say = |check: &&doctor::Check| doctor::check_text(check).trim_end().to_owned();
    match report.gate(Feature::Pads, Targets::One(name)) {
        doctor::Gate::Go { warnings, .. } => Ok(warnings.iter().map(say).collect()),
        doctor::Gate::Stop { missing } => Err(missing.iter().map(say).collect()),
    }
}

/// What `pads` reads of the machine.
pub struct Machine<'a> {
    pub registry: &'a AdapterRegistry,
    pub host: &'a Host,
    pub resolver: &'a Resolver<'a>,
    pub processes: &'a dyn ProcessList,
    pub automap: &'a AutoMapView,
    /// The doctor's checks of `pads` for a target.
    pub gate: &'a dyn Fn(&str) -> Gate,
}

/// Lists, judges and with `--fix` rewrites the bindings of `targets` (the intent's) that `request`
/// names, or of every emulator of the intent. A target that cannot be done does not stop the
/// others.
pub fn run(
    targets: &BTreeMap<String, Target>,
    machine: &Machine<'_>,
    request: &Request<'_>,
) -> Report {
    let named = !request.targets.is_empty();
    let mut names: Vec<&str> = if named {
        request.targets.iter().map(String::as_str).collect()
    } else {
        targets
            .iter()
            .filter(|(_, target)| target.kind != TargetKind::Frontend)
            .map(|(name, _)| name.as_str())
            .collect()
    };
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|name| seen.insert(*name));
    Report {
        targets: names
            .into_iter()
            .map(|name| one(name, targets.get(name), machine, request))
            .collect(),
    }
}

fn report(name: &str, state: model::TargetState, notes: Vec<String>) -> model::TargetReport {
    model::TargetReport {
        name: name.to_owned(),
        state,
        notes,
    }
}

fn one(
    name: &str,
    target: Option<&Target>,
    machine: &Machine<'_>,
    request: &Request<'_>,
) -> model::TargetReport {
    use model::TargetState::{NotChecked, Refused, Skipped};
    let Some(target) = target else {
        return report(
            name,
            Refused(format!("the intent has no target `{name}`")),
            Vec::new(),
        );
    };
    match target.kind {
        TargetKind::Frontend => {
            return report(
                name,
                Refused(format!("`{name}` is a frontend: it has no pad bindings")),
                Vec::new(),
            );
        }
        TargetKind::Generic => {
            return report(
                name,
                NotChecked(
                    "a generic target is a set of files emukeep does not know the bindings of"
                        .to_owned(),
                ),
                Vec::new(),
            );
        }
        TargetKind::Emulator => {}
    }
    let Some(adapter) = machine.registry.adapter(name, target) else {
        return report(
            name,
            Refused(format!("emukeep has no adapter for `{name}` yet")),
            Vec::new(),
        );
    };
    let installs = adapter.installs();
    if installs.is_empty() {
        let state = if request.targets.iter().any(|named| named == name) {
            Refused(format!("no install of `{name}` was found"))
        } else {
            Skipped(format!("no install of `{name}` was found"))
        };
        return report(name, state, Vec::new());
    }
    let mut notes = match (machine.gate)(name) {
        Ok(warnings) => warnings,
        Err(missing) => return report(name, Refused(missing.join("; ")), Vec::new()),
    };
    if let Some(note) = automap_note(name, machine.automap, request) {
        notes.push(note);
    }
    let mut checked: Vec<(Install, model::InstallReport)> = Vec::new();
    for install in installs {
        if let Some(found) =
            inspect::install(adapter.as_ref(), &install, machine.host, machine.resolver)
        {
            checked.push((install, found));
        }
    }
    if checked.is_empty() {
        return report(
            name,
            NotChecked("its adapter lists no pad bindings".to_owned()),
            notes,
        );
    }
    let (installs, mut reports): (Vec<Install>, Vec<model::InstallReport>) =
        checked.into_iter().unzip();
    notes.extend(fix::run(
        name,
        adapter.as_ref() as &dyn Adapter,
        &installs,
        &mut reports,
        request,
        &fix::Machine {
            processes: machine.processes,
            automap: machine.automap,
        },
    ));
    report(name, model::TargetState::Installs(reports), notes)
}

/// What to say of AutoMap when `pads` only reports for the target.
fn automap_note(name: &str, view: &AutoMapView, request: &Request<'_>) -> Option<String> {
    match view {
        AutoMapView::Known(states)
            if states.get(name).is_some_and(|state| state.on) && !request.fix =>
        {
            Some(format!(
                "AutoMap is on for {name}: EmuDeck rewrites its pad bindings at each launch, so `pads` only reports for it"
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
