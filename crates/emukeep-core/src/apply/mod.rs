mod changes;
mod first_run;
mod games;
mod global;
mod layouts;
mod outcome;
mod placements;
pub mod prune;
mod removed;
mod render;
mod running;
mod save;
mod stage;
mod target;
mod writes;

use crate::adapters::{Adapter, ProcessList};
use crate::display::Matched;
use crate::intent::{Intent, Target};

pub use first_run::{FIRST_RUN_CAP, FirstRun, Pending, Start, global_entries, how, needed};
pub use layouts::{Layouts, wanted as wants_layout};
pub use outcome::{Change, MatchedProfile, Report, Status, TargetOutcome};
pub use render::{json, text};
pub use running::running_refusal;
pub use writes::{Writes, writes};

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub targets: &'a [String],
    pub dry_run: bool,
    pub force: bool,
    pub display: Option<&'a Matched>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    Go { warnings: Vec<String> },
    Stop { missing: Vec<String> },
}

pub trait Adapters {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>>;
}

impl Adapters for crate::adapters::AdapterRegistry {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        crate::adapters::AdapterRegistry::adapter(self, name, target)
    }
}

pub struct Machine<'a> {
    pub adapters: &'a dyn Adapters,
    pub processes: &'a dyn ProcessList,
    pub gate: &'a dyn Fn(&str) -> Admission,
    pub layouts: &'a dyn Layouts,
    pub first_run: &'a dyn FirstRun,
}

pub fn run(intent: &Intent, machine: &Machine<'_>, request: &Request<'_>) -> Report {
    let named = !request.targets.is_empty();
    let mut names: Vec<&str> = if named {
        request.targets.iter().map(String::as_str).collect()
    } else {
        intent.targets().keys().map(String::as_str).collect()
    };
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|name| seen.insert(*name));
    Report {
        dry_run: request.dry_run,
        display: request.display.map(|matched| MatchedProfile {
            profile: matched.profile.clone(),
            why: matched.why.clone(),
        }),
        targets: names
            .into_iter()
            .map(|name| match intent.targets().get(name) {
                Some(_) if machine.first_run.interrupted() => {
                    TargetOutcome::new(name, Status::Refused)
                        .because("not applied: a first run was interrupted")
                }
                Some(target) => target::apply(intent, machine, request, name, target),
                None => TargetOutcome::new(name, Status::Refused)
                    .because(format!("the intent has no target `{name}`")),
            })
            .collect(),
    }
}
