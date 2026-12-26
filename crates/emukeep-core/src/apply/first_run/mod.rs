//! The first run: an installed target with no config yet is started once, headless, on the user's
//! real home, so that it writes its own defaults before the intent is written over them.
//!
//! What starting and closing a program takes is not this context's to know: the command that runs
//! `apply` hands in a [`FirstRun`], so this context names no `update` type.
//!
//! - **The seeds do not stay.** A recipe's seeds keep the target from asking a question at its
//!   start; they are written into the new config before it and removed after it, and staging then
//!   writes what the intent says of those keys.
//! - **A run that does not finish leaves no config**, or a half-made one would make the next apply
//!   skip the first run for good. Only files that were not there before it are removed.

mod need;
mod run;

use std::path::PathBuf;
use std::time::Duration;

use crate::adapters::{Adapter, ProbeRecipe, StartCommand};

pub use need::{Pending, global_entries, needed};
pub(super) use run::run;

/// How long one first run may take, counted from the program's start.
pub const FIRST_RUN_CAP: Duration = Duration::from_secs(60);

/// One start of a target to have it write its config.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    /// The target's name in the intent.
    pub target: &'a str,
    pub command: &'a StartCommand,
    /// How it is started and closed. Its seeds and folders are already there.
    pub recipe: &'a ProbeRecipe,
    /// The config files waited for: the run is done once they are written and it is closed.
    pub written: &'a [PathBuf],
}

/// Where `apply` gets a target started once.
pub trait FirstRun {
    /// Starts it, waits for `written` and closes it, within [`FIRST_RUN_CAP`]. The reason, when
    /// it could not be started, did not write, or was killed; nothing of it is then running.
    fn start(&self, start: &Start<'_>) -> Result<(), String>;

    /// Runs `run`, which makes one first run from its seeds to its clean-up, with the user's stop
    /// caught: a signal that ended emukeep in the middle would leave the seeds as a config.
    fn guarded(&self, run: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String>;

    /// Whether the user asked emukeep to stop during a first run, after which nothing more is
    /// applied.
    fn interrupted(&self) -> bool;
}

/// What to start for `install` and how. The reason, when the target cannot be first-run.
pub fn how(
    adapter: &dyn Adapter,
    install: &crate::adapters::Install,
) -> Result<(StartCommand, ProbeRecipe), String> {
    let recipe = adapter
        .first_run_recipe(install)
        .map_err(|unsupported| unsupported.to_string())?;
    let command = adapter
        .first_run_command(install)
        .ok_or("no command to start it with was found")?;
    Ok((command, recipe))
}

/// Why `name` is refused when it needs a first run, to write `missing`, that cannot be made or
/// did not work.
pub(super) fn refusal(name: &str, missing: &[PathBuf], why: &str) -> String {
    let missing: Vec<String> = missing
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    format!(
        "{name} has no config yet ({}) and emukeep could not have it write one: {why}; \
         start it once so it writes its config, then apply again",
        missing.join(", ")
    )
}
