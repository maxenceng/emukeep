mod need;
mod run;

use std::path::PathBuf;
use std::time::Duration;

use crate::adapters::{Adapter, ProbeRecipe, StartCommand};

pub use need::{Pending, global_entries, needed};
pub(super) use run::run;

pub const FIRST_RUN_CAP: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub target: &'a str,
    pub command: &'a StartCommand,
    pub recipe: &'a ProbeRecipe,
    pub written: &'a [PathBuf],
}

pub trait FirstRun {
    fn start(&self, start: &Start<'_>) -> Result<(), String>;

    fn guarded(&self, run: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String>;

    fn interrupted(&self) -> bool;
}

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
