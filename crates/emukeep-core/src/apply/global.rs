use std::path::{Path, PathBuf};

use super::Change;
use super::stage::describe;
use crate::adapters::{Adapter, GlobalFiles, Install, OpenFile, PlacedFolder};
use crate::display::Matched;
use crate::intent::{Content, ContentRef, Enabling, Intent, Scope};

pub(super) struct StagedGlobal {
    pub own: Vec<OpenFile>,
    pub folders: Vec<PlacedFolder>,
    pub warnings: Vec<String>,
    pub changes: Vec<Change>,
}

pub(super) fn is_staged(adapter: &dyn Adapter, content: &Content, files: &Path) -> bool {
    match content {
        Content::Enable(_) => true,
        Content::Place(relative) => {
            files.join(relative).is_dir() || adapter.stages_placed_file(relative)
        }
    }
}

pub(super) fn stage(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    install: &Install,
    own: Vec<OpenFile>,
    display: Option<&Matched>,
) -> Result<StagedGlobal, String> {
    let files = intent.files_dir();
    let mut staged = GlobalFiles::new(own);
    let mut changes = Vec::new();
    for item in contents(adapter, intent, name, &files) {
        let before = snapshot(&staged);
        let content = match (&item.content, display) {
            (Content::Enable(enabling), Some(matched)) => Content::Enable(with_display(
                adapter,
                install,
                &mut staged,
                enabling,
                matched,
            )?),
            _ => item.content.clone(),
        };
        adapter
            .stage_global_content(install, &mut staged, &files, &content)
            .map_err(describe)?;
        changes.extend(gained(&content, &before, &snapshot(&staged)));
    }
    Ok(StagedGlobal {
        own: staged.own.into_iter().filter(OpenFile::changed).collect(),
        folders: staged.folders,
        warnings: staged.warnings,
        changes,
    })
}

fn with_display(
    adapter: &dyn Adapter,
    install: &Install,
    staged: &mut GlobalFiles,
    enabling: &Enabling,
    matched: &Matched,
) -> Result<Enabling, String> {
    let chosen = adapter
        .display_presets(install, staged, enabling, matched)
        .map_err(describe)?;
    for warning in chosen.warnings {
        if !staged.warnings.contains(&warning) {
            staged.warnings.push(warning);
        }
    }
    let mut presets = chosen.presets;
    presets.extend(enabling.presets.clone());
    Ok(Enabling {
        name: enabling.name.clone(),
        presets,
    })
}

fn contents<'a>(
    adapter: &dyn Adapter,
    intent: &'a Intent,
    name: &str,
    files: &Path,
) -> Vec<&'a ContentRef> {
    let (places, enables): (Vec<_>, Vec<_>) = intent
        .content()
        .iter()
        .filter(|c| {
            c.target == name && c.scope == Scope::Global && is_staged(adapter, &c.content, files)
        })
        .partition(|c| matches!(c.content, Content::Place(_)));
    places.into_iter().chain(enables).collect()
}

fn snapshot(staged: &GlobalFiles) -> Vec<(PathBuf, String)> {
    staged
        .own
        .iter()
        .filter(|file| file.changed())
        .map(|file| (file.path.clone(), file.codec.render().to_owned()))
        .chain(
            staged
                .folders
                .iter()
                .map(|folder| (folder.destination.clone(), String::new())),
        )
        .collect()
}

fn gained(
    content: &Content,
    before: &[(PathBuf, String)],
    after: &[(PathBuf, String)],
) -> Vec<Change> {
    match content {
        Content::Place(_) => after
            .iter()
            .filter(|file| !before.contains(file))
            .map(|(path, _)| Change::Placed { path: path.clone() })
            .collect(),
        Content::Enable(enabling) if before != after => vec![Change::EnabledGlobally {
            name: enabling.name.clone(),
        }],
        Content::Enable(_) => Vec::new(),
    }
}
