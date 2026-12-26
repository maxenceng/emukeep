//! The apply context: writing the intent into each target's own files.
//!
//! [`run`] is the one use case, an apply run over the intent's targets. Each target ends
//! [written](Status::Written), [unchanged](Status::Unchanged), [skipped](Status::Skipped),
//! [refused](Status::Refused) or [failed](Status::Failed), with its reason, and a target that is
//! refused or fails does not stop the others. A target goes through, in order:
//!
//! 1. its adapter and installs: no install skips it, or refuses it when it was named;
//! 2. whether it runs: a running target is refused, one whose process list cannot be read is
//!    refused unless `--force`, one with no declared process is written with a warning;
//! 3. the doctor's checks of the target, handed in as an [`Admission`] so this context never
//!    reads `doctor`: a missing check refuses it;
//! 4. a [first run](first_run) when its config is missing and the intent has something to write
//!    into it, which `--dry-run` only reports;
//! 5. staging, all in memory: the intent's global and per-game native entries translated for each
//!    install's version, then each game's content (a file placed before any name is enabled),
//!    then the adapter's judgement of the run as a whole, then global content;
//!    The layouts and hotkeys of the intent are staged in the same step, for the plan the
//!    machine's [`Layouts`] gives each install: a target whose layout needs the id of a pad, with
//!    no pad known, skips its layout with a warning and still has the rest written;
//! 6. saving, which only a run that is not `--dry-run` does, every changed file with its original
//!    bytes held in memory, then reading each saved settings file back, then placing global
//!    content. A failure at any step puts back what was written and fails the target.
//!
//! Decisions someone could reverse without knowing why:
//!
//! - **A process list that cannot be read refuses the target unless `--force`.** The target may
//!   run, and apply never writes a running target; `--force` is the user vouching that it does
//!   not. A target known to run is refused with `--force` too.
//! - **Global content is placed after every file is saved and read back**, and each destination's
//!   bytes are taken before the first write, so a placement that fails is put back with the
//!   rest. Placing needs no staging of its own: the adapter's destination query refuses what
//!   placing would refuse before anything is written, and a file already at its destination
//!   with the same bytes is left alone.
//! - **Per game, a file is placed before any name is enabled**, whatever order the intent lists
//!   them in, since enabling sees only what was staged before it.
//! - **Every install of a target is written**, each with the translations of its own version; two
//!   installs that would save different text to one file refuse the target.
//! - **The matched display profile is written with the global entries**, as a request that
//!   carries one: its native entries, then what its adapter turns its render target, aspect and
//!   docked flag into, all translated for each install's version, inherited by a game's file
//!   where the adapter copies global entries into it, and read back like any entry. A key a
//!   native entry also names is that entry's. A profile that did not match is left out, and its
//!   keys stay as the files hold them. A request with no display writes no profile at all.
//! - **The read-back compares each key with what the file held in memory when it was staged**,
//!   so it needs no second idea of what a value reads as; what the emulator drops when it loads
//!   the file is `check-update`'s probe.
//!   A mismatch is therefore reported as what it can mean, a file changed under emukeep or a codec
//!   that did not keep the value, and never as the emulator rejecting it, which this cannot see.
//! - **A named target that the intent does not hold is refused as a target**, and the others
//!   still run.

mod changes;
mod first_run;
mod games;
mod global;
mod layouts;
mod outcome;
mod placements;
pub mod prune;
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

/// What `apply` was asked.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The targets named on the command line; none means every target of the intent.
    pub targets: &'a [String],
    pub dry_run: bool,
    pub force: bool,
    /// The display profile that matched what is detected, which is written with the global
    /// entries; `None` writes none, and a profile's entries and render target are left alone.
    pub display: Option<&'a Matched>,
}

/// What a check found about one target before it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    Go { warnings: Vec<String> },
    Stop { missing: Vec<String> },
}

/// Where `apply` gets the adapter of a target.
pub trait Adapters {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>>;
}

impl Adapters for crate::adapters::AdapterRegistry {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        crate::adapters::AdapterRegistry::adapter(self, name, target)
    }
}

/// What `apply` reads of the machine.
pub struct Machine<'a> {
    pub adapters: &'a dyn Adapters,
    pub processes: &'a dyn ProcessList,
    pub gate: &'a dyn Fn(&str) -> Admission,
    /// The layouts of the intent for each install, planned by whoever knows the pads.
    pub layouts: &'a dyn Layouts,
    /// What starts a target once to have it write its config.
    pub first_run: &'a dyn FirstRun,
}

/// Applies `intent` to the targets `request` names, or to all of them. A target that is refused
/// or fails does not stop the others.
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
