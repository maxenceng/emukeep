use std::fs;
use std::path::PathBuf;

use super::stage::describe;
use crate::adapters::{Adapter, AdapterError};
use crate::intent::{Content, Intent, Scope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placement {
    pub relative: PathBuf,
    pub destination: PathBuf,
}

pub(super) fn plan(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
) -> Result<Vec<Placement>, String> {
    let files = intent.files_dir();
    let mut planned: Vec<Placement> = Vec::new();
    for item in intent
        .content()
        .iter()
        .filter(|c| c.target == name && c.scope == Scope::Global)
    {
        if super::global::is_staged(adapter, &item.content, &files) {
            continue;
        }
        let Content::Place(relative) = &item.content else {
            continue;
        };
        let destination = adapter
            .content_destination(&files, relative)
            .map_err(describe)?;
        if planned.iter().any(|p| p.destination == destination) {
            continue;
        }
        if !holds(&files.join(relative), &destination)? {
            planned.push(Placement {
                relative: relative.clone(),
                destination,
            });
        }
    }
    Ok(planned)
}

fn holds(source: &std::path::Path, destination: &std::path::Path) -> Result<bool, String> {
    let wanted = fs::read(source).map_err(|err| {
        describe(AdapterError::Io {
            path: source.to_owned(),
            message: err.to_string(),
        })
    })?;
    if fs::symlink_metadata(destination).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Ok(false);
    }
    match fs::read(destination) {
        Ok(held) => Ok(held == wanted),
        Err(err) if crate::adapters::restore::absent(&err) => Ok(false),
        Err(err) => Err(describe(AdapterError::Io {
            path: destination.to_owned(),
            message: err.to_string(),
        })),
    }
}
