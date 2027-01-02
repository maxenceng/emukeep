use std::collections::HashSet;
use std::path::Path;

use super::stage::{Staged, StagedInstall};
use crate::adapters::restore::{Backup, backup, failed};
use crate::adapters::{Adapter, OpenFile};

pub(super) enum Unsaved {
    Refused(String),
    Failed(String),
}

pub(super) fn save(adapter: &dyn Adapter, staged: &Staged, files: &Path) -> Result<(), Unsaved> {
    let mut saved: Vec<&OpenFile> = Vec::new();
    for file in staged.installs.iter().flat_map(StagedInstall::changed) {
        let repeats = saved
            .iter()
            .rfind(|done| done.path == file.path)
            .is_some_and(|done| done.codec.render() == file.codec.render());
        if !repeats {
            saved.push(file);
        }
    }
    let paths: Vec<(&Path, bool)> = saved
        .iter()
        .map(|file| (file.path.as_path(), file.codec.is_content()))
        .chain(
            staged
                .placements
                .iter()
                .map(|p| (p.destination.as_path(), true)),
        )
        .collect();
    let mut backups = Vec::new();
    for (path, replaced_link) in paths {
        backups.push(backup(path, replaced_link).map_err(Unsaved::Refused)?);
    }
    for (index, file) in saved.iter().enumerate() {
        file.save()
            .map_err(|err| Unsaved::Failed(failed(&backups[..index], &err.to_string())))?;
    }
    for install in &staged.installs {
        read_back(adapter, install)
            .map_err(|reason| Unsaved::Failed(failed(&backups[..saved.len()], &reason)))?;
    }
    for (index, placement) in staged.placements.iter().enumerate() {
        adapter
            .place_content(files, &placement.relative)
            .map_err(|err| {
                Unsaved::Failed(failed(&backups[..=saved.len() + index], &err.to_string()))
            })?;
    }
    place_folders(staged, &backups)
}

fn place_folders(staged: &Staged, backups: &[Backup]) -> Result<(), Unsaved> {
    let mut placed = Vec::new();
    let mut seen = HashSet::new();
    for folder in staged.installs.iter().flat_map(StagedInstall::folders) {
        if !seen.insert(&folder.destination) {
            continue;
        }
        match folder.place() {
            Ok(done) => placed.push(done),
            Err(err) => {
                let mut stuck = String::new();
                for done in placed.into_iter().rev() {
                    if let Err(undo) = done.undo() {
                        stuck.push_str(&format!("; {undo} could not be put back"));
                    }
                }
                return Err(Unsaved::Failed(format!(
                    "{}{stuck}",
                    failed(backups, &err.to_string())
                )));
            }
        }
    }
    for done in placed {
        done.commit();
    }
    Ok(())
}

fn read_back(adapter: &dyn Adapter, install: &StagedInstall) -> Result<(), String> {
    for expected in &install.expected {
        let Some(staged) = install.staged_file(expected) else {
            continue;
        };
        let reopened = install.reopen(adapter, expected)?;
        for key in &expected.keys {
            let read = |file: &OpenFile| file.codec.get(key).map_err(|err| err.to_string());
            let (wanted, found) = (read(staged)?, read(&reopened)?);
            if wanted != found {
                return Err(format!(
                    "{} reads {key} as {found:?} after saving, not {wanted:?}: the file changed under emukeep or its codec did not keep the value",
                    expected.path.display()
                ));
            }
        }
    }
    for path in install.layout_files.iter().chain(&install.undone_files) {
        let Some(staged) = install.changed().filter(|file| file.path == *path).last() else {
            continue;
        };
        let found = std::fs::read_to_string(path)
            .map_err(|err| format!("{} could not be read after saving: {err}", path.display()))?;
        if found != staged.codec.render() {
            return Err(format!(
                "{} reads differently after saving than what was staged: the file changed under emukeep or its codec did not keep what was written",
                path.display()
            ));
        }
    }
    Ok(())
}
