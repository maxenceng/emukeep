//! What an apply of one target would write now, without writing it: the paths a caller backs up
//! before it changes what the target runs (`update`, before a promotion).

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::Adapters;
use super::first_run::{self, Pending};
use super::layouts::{Layouts, write_in};
use super::stage::{StagedInstall, stage};
use crate::adapters::{Adapter, Install};
use crate::display::Matched;
use crate::intent::{Intent, Scope};

/// The paths an apply would write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Writes {
    /// Every file saved or placed: settings files, per-game files, content files.
    pub files: Vec<PathBuf>,
    /// Every folder placed whole, such as a Cemu graphic pack.
    pub folders: Vec<PathBuf>,
}

/// What an apply of `name` would write, staged exactly as a dry run stages it; nothing when the
/// target has no install. For a target that needs a first run, the files its entries go to; one
/// that also has content or a layout to write is refused, as a caller's backup would miss them.
/// The reason when the target cannot be staged.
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
    let laid_out = |install: &Install| write_in(layouts, intent, name, adapter.as_ref(), install);
    let pending = first_run::needed(
        adapter.as_ref(),
        intent,
        name,
        &installs,
        display,
        &laid_out,
    );
    if !pending.is_empty() {
        // Nothing can be staged until the first run has made the config, and where content and
        // layouts go is only known by staging them.
        if intent.content().iter().any(|item| item.target == name) || installs.iter().any(laid_out)
        {
            return Err(format!(
                "{name} has no config yet, so the content and layouts of the intent cannot be placed: run `emukeep apply {name}` first"
            ));
        }
        return Ok(Writes {
            files: entry_files(adapter.as_ref(), intent, name, &installs, &pending),
            folders: Vec::new(),
        });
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

/// Every file the entries of `name` may be written to, in every install: the configs, there or
/// not, and the games' own files.
fn entry_files(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    installs: &[Install],
    pending: &[Pending],
) -> Vec<PathBuf> {
    let mut files: BTreeSet<PathBuf> = pending.iter().flat_map(Pending::paths).collect();
    for install in installs {
        files.extend(install.files.values().cloned());
        for entry in intent.entries_of(name) {
            if let Scope::Game { id, .. } = &entry.scope
                && let Ok(path) = adapter.game_file(install, id, &entry.key.file)
            {
                files.insert(path);
            }
        }
    }
    files.into_iter().collect()
}
