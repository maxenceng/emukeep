//! What an apply of one target would write now, without writing it: the paths a caller backs up
//! before it changes what the target runs (`update`, before a promotion).

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::Adapters;
use super::first_run;
use super::layouts::{Layouts, write_in};
use super::stage::{StagedInstall, stage};
use crate::display::Matched;
use crate::intent::Intent;

/// The paths an apply would write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Writes {
    /// Every file saved or placed: settings files, per-game files, content files.
    pub files: Vec<PathBuf>,
    /// Every folder placed whole, such as a Cemu graphic pack.
    pub folders: Vec<PathBuf>,
}

/// What an apply of `name` would write, staged exactly as a dry run stages it; nothing when the
/// target has no install. The reason when the target cannot be staged, which one that needs a first
/// run never can: nothing is staged in a config that is not there.
pub fn writes(
    intent: &Intent,
    adapters: &dyn Adapters,
    layouts: &dyn Layouts,
    display: Option<&Matched>,
    name: &str,
) -> Result<Writes, String> {
    let target = intent
        .targets()
        .get(name)
        .ok_or_else(|| format!("the intent has no target `{name}`"))?;
    let adapter = adapters
        .adapter(name, target)
        .ok_or_else(|| format!("emukeep has no adapter for `{name}` yet"))?;
    let installs = adapter.installs();
    if installs.is_empty() {
        return Ok(Writes::default());
    }
    let pending = first_run::needed(
        adapter.as_ref(),
        intent,
        name,
        &installs,
        display,
        &|install| write_in(layouts, intent, name, adapter.as_ref(), install),
    );
    if !pending.is_empty() {
        return Err(format!(
            "{name} has no config yet: run `emukeep apply {name}` first, which starts it once to create it"
        ));
    }
    let staged = stage(adapter.as_ref(), intent, layouts, display, name, installs)?;
    let files: BTreeSet<PathBuf> = staged
        .installs
        .iter()
        .flat_map(StagedInstall::changed)
        .map(|file| file.path.clone())
        .chain(
            staged
                .placements
                .iter()
                .map(|placement| placement.destination.clone()),
        )
        .collect();
    let folders: BTreeSet<PathBuf> = staged
        .installs
        .iter()
        .flat_map(StagedInstall::folders)
        .map(|folder| folder.destination.clone())
        .collect();
    Ok(Writes {
        files: files.into_iter().collect(),
        folders: folders.into_iter().collect(),
    })
}
