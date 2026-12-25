//! The paths `import <path>…` names: which system each is for, and the refusals that come before
//! anything is touched.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::Machine;
use super::item::Run;
use super::names::{archive_base, is_later_volume, later_volumes_of};
use super::settle::look;
use crate::intent::{IMPORT_SYSTEMS, Intent, import_systems_text};

/// Each path with its system, or why the run is refused. Nothing is changed.
pub(super) fn resolve(
    intent: &Intent,
    machine: &Machine<'_>,
    home: &Path,
    paths: &[PathBuf],
    system: Option<&str>,
) -> Result<Vec<(String, PathBuf)>, String> {
    if let Some(system) = system
        && !IMPORT_SYSTEMS.contains(&system)
    {
        return Err(format!(
            "no system `{system}` is handled: expected {}",
            import_systems_text()
        ));
    }
    let folders: Vec<(String, PathBuf)> = intent
        .watch_folders()
        .into_iter()
        .map(|watch| {
            let folder = watch.path(home);
            (watch.system, fs::canonicalize(&folder).unwrap_or(folder))
        })
        .collect();
    let mut found = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| format!("{} names no file", path.display()))?;
        let folder = fs::canonicalize(path.parent().unwrap_or(Path::new(".")))
            .map_err(|err| format!("{} cannot be read: {err}", path.display()))?;
        let at = folder.join(&name);
        at.symlink_metadata()
            .map_err(|err| format!("{} cannot be read: {err}", path.display()))?;
        if look(&at).partial {
            return Err(format!(
                "{} is a download that is not finished: import it once it is whole",
                path.display()
            ));
        }
        if is_later_volume(&name) {
            return Err(format!(
                "{} is a later volume of an archive: name its first volume",
                path.display()
            ));
        }
        let system = match system {
            Some(system) => system.to_owned(),
            None => folders
                .iter()
                .find(|(_, watch)| at.starts_with(watch))
                .map(|(system, _)| system.clone())
                .ok_or_else(|| {
                    format!(
                        "{} is in no watch folder: name its system with --system",
                        path.display()
                    )
                })?,
        };
        if machine.importers.get(&system).is_none() {
            return Err(format!(
                "{system} is not supported yet: nothing imports its files"
            ));
        }
        found.push((system, at));
    }
    Ok(found)
}

impl Run<'_> {
    /// Imports each named item now, without waiting for it to settle.
    pub(super) fn named(&mut self, items: &[(String, PathBuf)]) {
        // A companion named beside its item (`a.iso a.dkey`) goes with that item, never alone.
        let taken: BTreeSet<PathBuf> = items
            .iter()
            .filter_map(|(system, path)| {
                let importer = self.machine.importers.get(system)?;
                Some(importer.companions(path))
            })
            .flatten()
            .collect();
        // In the order the importer asks for, the order named within each rank.
        let mut items: Vec<&(String, PathBuf)> = items.iter().collect();
        items.sort_by_key(|(system, path)| {
            self.machine
                .importers
                .get(system)
                .map_or(0, |importer| importer.order(path))
        });
        for (system, path) in items {
            if self.interrupted() {
                return;
            }
            if taken.contains(path) {
                continue;
            }
            let Some(importer) = self.machine.importers.get(system) else {
                continue;
            };
            if self.holds(system, importer) {
                continue;
            }
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if archive_base(&name).is_some() && path.is_file() {
                let siblings: Vec<String> = path
                    .parent()
                    .and_then(|folder| fs::read_dir(folder).ok())
                    .into_iter()
                    .flatten()
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect();
                let folder = path.parent().unwrap_or(Path::new("."));
                let volumes: Vec<PathBuf> =
                    later_volumes_of(&name, siblings.iter().map(String::as_str))
                        .into_iter()
                        .map(|part| folder.join(part))
                        .collect();
                self.archive(system, importer, path, &volumes);
            } else {
                let companions: Vec<PathBuf> = importer
                    .companions(path)
                    .into_iter()
                    .filter(|companion| companion.symlink_metadata().is_ok())
                    .collect();
                self.loose(system, importer, path, &companions);
            }
        }
    }
}
