use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::set::{Disc, DiscSet};
use super::steps::Step;
use crate::adapters::{ContentFolder, RetroArchAdapter};

pub(super) struct Source<'a> {
    pub retroarch: &'a RetroArchAdapter,
    pub core: &'a str,
    pub backups: &'a Path,
}

#[derive(Debug, Default)]
pub(super) struct Renames {
    pub steps: Vec<Step>,
    pub notes: Vec<String>,
}

impl Source<'_> {
    pub fn renames(&self, set: &DiscSet, old_dir: &Path, new_dir: &Path) -> Renames {
        let name = set.name();
        let first_stem = &set.first().stem();
        let other_stems: Vec<String> = set.discs().iter().skip(1).map(Disc::stem).collect();
        let own: BTreeSet<&str> = set.discs().iter().flat_map(Disc::files).collect();
        let mut renames = Renames::default();
        let folders = match self.retroarch.content_folders(self.core, old_dir, new_dir) {
            Ok(folders) => folders,
            Err(crate::adapters::AdapterError::NoInstall { .. }) => return renames,
            Err(err) => {
                renames
                    .notes
                    .push(format!("RetroArch's saves were not looked for: {err}"));
                return renames;
            }
        };
        let mut made: Vec<PathBuf> = Vec::new();
        let mut left = 0;
        let mut seen: Vec<(PathBuf, PathBuf)> = Vec::new();
        for folder in folders {
            if seen.contains(&(folder.from.clone(), folder.to.clone())) {
                continue;
            }
            seen.push((folder.from.clone(), folder.to.clone()));
            let (found, others) = files_named(&folder, first_stem, &other_stems, &own);
            left += others;
            for file in found {
                let renamed = format!("{name}{}", &file[first_stem.len()..]);
                let from = folder.from.join(&file);
                let to = folder.to.join(&renamed);
                if to.symlink_metadata().is_ok() {
                    renames.notes.push(format!(
                        "{} already exists: {file} is not renamed",
                        to.display()
                    ));
                    continue;
                }
                for dir in missing_dirs(&folder.to, new_dir) {
                    if !made.contains(&dir) {
                        renames.steps.push(Step::MakeDir(dir.clone()));
                        made.push(dir);
                    }
                }
                renames.steps.push(Step::Backup {
                    from: from.clone(),
                    to: self.backups.join(folder.kind.label()).join(&file),
                });
                renames.steps.push(Step::Move { from, to });
            }
        }
        if left > 0 {
            renames.notes.push(format!(
                "{left} RetroArch file(s) named after the other discs stay as they are"
            ));
        }
        renames
    }
}

fn files_named(
    folder: &ContentFolder,
    stem: &str,
    others: &[String],
    own: &BTreeSet<&str>,
) -> (Vec<String>, usize) {
    let Ok(entries) = fs::read_dir(&folder.from) else {
        return (Vec::new(), 0);
    };
    let mut found = Vec::new();
    let mut other = 0;
    for entry in entries.filter_map(Result::ok) {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) || own.contains(name.as_str()) {
            continue;
        }
        if name.starts_with(&format!("{stem}.")) {
            found.push(name);
        } else if others.iter().any(|o| name.starts_with(&format!("{o}."))) {
            other += 1;
        }
    }
    found.sort();
    (found, other)
}

fn missing_dirs(dir: &Path, new_dir: &Path) -> Vec<PathBuf> {
    let mut missing = Vec::new();
    let mut at = dir;
    while !at.exists() && at != new_dir {
        missing.push(at.to_owned());
        match at.parent() {
            Some(parent) => at = parent,
            None => break,
        }
    }
    missing.reverse();
    missing
}
