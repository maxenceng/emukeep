//! What a staged target would change, as `--dry-run` lists it and the report keeps it.

use super::Change;
use super::stage::Staged;
use crate::adapters::Adapter;

/// The changes of every install: for each settings file saved, the keys whose values differ from
/// what the file holds now, then the content placed or enabled. The reason, when a file cannot
/// be opened again to compare with.
pub(super) fn of(adapter: &dyn Adapter, staged: &Staged) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for install in &staged.installs {
        for expected in &install.expected {
            let Some(after) = install.staged_file(expected) else {
                continue;
            };
            let before = install.reopen(adapter, expected)?;
            let mut keys = Vec::new();
            for key in &expected.keys {
                let value = |file: &crate::adapters::OpenFile| {
                    file.codec.get(key).map_err(|err| err.to_string())
                };
                if value(&before)? != value(after)? {
                    keys.push(key.to_string());
                }
            }
            let change = Change::Keys {
                path: expected.path.clone(),
                keys,
            };
            // Installs that share a file each stage what one write does.
            if matches!(&change, Change::Keys { keys, .. } if !keys.is_empty())
                && !changes.contains(&change)
            {
                changes.push(change);
            }
        }
        for path in &install.layout_files {
            let change = Change::Layout { path: path.clone() };
            if !changes.contains(&change) {
                changes.push(change);
            }
        }
        // Installs that share a folder or a file each stage what one write does.
        for change in &install.content {
            if !changes.contains(change) {
                changes.push(change.clone());
            }
        }
    }
    changes.extend(staged.placements.iter().map(|placement| Change::Placed {
        path: placement.destination.clone(),
    }));
    Ok(changes)
}
