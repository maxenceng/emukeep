use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::find::{Swap, Updates, swaps_in};
use super::names;
use super::version::{Identity, Version};
use crate::import::pass::{Recovered, Recovery};

type Rename = fn(&Path, &Path) -> io::Result<()>;

pub(in crate::import) fn survey<'a>(
    mut folders: Vec<PathBuf>,
    mut problems: Vec<String>,
    updates: &(impl Updates + ?Sized),
) -> Option<Recovery<'a>> {
    let mut seen = BTreeSet::new();
    folders
        .retain(|folder| seen.insert(fs::canonicalize(folder).unwrap_or_else(|_| folder.clone())));
    let mut swaps = Vec::new();
    for folder in folders {
        match swaps_in(&folder, updates) {
            Ok(found) => swaps.extend(found),
            Err(err) => problems.push(format!(
                "{} cannot be read, so an interrupted swap there is not seen: {err}",
                folder.display()
            )),
        }
    }
    if swaps.is_empty() && problems.is_empty() {
        return None;
    }
    let waiting = swaps
        .iter()
        .any(|swap| !swap.staged.is_empty() || !swap.set_aside.is_empty());
    let read: Vec<(Swap, Judged)> = swaps
        .into_iter()
        .map(|swap| {
            let judged = Judged::of(&swap, updates);
            (swap, judged)
        })
        .collect();
    Some(Recovery {
        waiting,
        finish: Box::new(move || {
            let mut found: Vec<Recovered> = problems.into_iter().map(Recovered::Warning).collect();
            for (swap, judged) in read {
                finish(swap, judged, |from, to| fs::rename(from, to), &mut found);
            }
            found
        }),
    })
}

struct Judged {
    installed: Option<Result<Identity, String>>,
    staged: Vec<(PathBuf, Result<Identity, String>)>,
}

impl Judged {
    fn of(swap: &Swap, updates: &(impl Updates + ?Sized)) -> Self {
        Self {
            installed: swap
                .installed
                .symlink_metadata()
                .is_ok()
                .then(|| updates.read(&swap.installed)),
            staged: swap
                .staged
                .iter()
                .map(|path| (path.clone(), updates.read(path)))
                .collect(),
        }
    }
}

fn finish(swap: Swap, judged: Judged, rename: Rename, found: &mut Vec<Recovered>) {
    for (path, why) in &swap.unread {
        found.push(Recovered::Warning(format!(
            "{} is left as it is: the old update set aside there cannot be read ({why})",
            path.display()
        )));
    }
    let installed = match judged.installed {
        None => None,
        Some(held) => match held.and_then(|one| one.version) {
            Ok(installed) => Some(installed),
            Err(why) => {
                for (staged, _) in judged.staged {
                    found.push(Recovered::Warning(format!(
                        "{} is left as it is: the installed update {} cannot be read ({why})",
                        staged.display(),
                        swap.installed.display()
                    )));
                }
                return;
            }
        },
    };
    let mut staged = Vec::new();
    for (path, held) in judged.staged {
        let version = held.and_then(|one| match &swap.title {
            Some(title) if *title != one.title => Err("it holds another title".to_owned()),
            _ => one.version,
        });
        match version {
            Ok(version) => staged.push((path, version)),
            Err(why) => found.push(Recovered::Warning(format!(
                "{} is left as it is: its version cannot be read ({why})",
                path.display()
            ))),
        }
    }
    let newest = take_newest(&mut staged);
    let mut set_aside = swap.set_aside;
    let current = match installed {
        Some(current) => replace(&swap.installed, current, newest, rename, &mut staged, found),
        None => fill(
            &swap.installed,
            newest,
            &mut set_aside,
            rename,
            &mut staged,
            found,
        ),
    };
    let Some(current) = current else {
        return;
    };
    found.extend(
        staged
            .into_iter()
            .map(|(path, version)| Recovered::Unneeded {
                path,
                why: format!(
                    "holds update {}, not newer than the installed {}",
                    version.label(),
                    current.label()
                ),
            }),
    );
    found.extend(
        set_aside
            .into_iter()
            .filter(|(_, version)| current.is_newer_than(version))
            .map(|(path, _)| replaced_by(path, &current)),
    );
}

fn take_newest(updates: &mut Vec<(PathBuf, Version)>) -> Option<(PathBuf, Version)> {
    let newest = (0..updates.len()).reduce(|best, one| {
        if updates[one].1.is_newer_than(&updates[best].1) {
            one
        } else {
            best
        }
    })?;
    Some(updates.remove(newest))
}

fn put_in_place(installed: &Path, version: &Version) -> Recovered {
    Recovered::PutInPlace(format!(
        "update {} left by an interrupted run was put in place as {}",
        version.label(),
        installed.display()
    ))
}

fn replaced_by(path: PathBuf, current: &Version) -> Recovered {
    Recovered::Unneeded {
        path,
        why: format!("was replaced by update {}", current.label()),
    }
}

fn replace(
    installed: &Path,
    current: Version,
    newest: Option<(PathBuf, Version)>,
    rename: Rename,
    staged: &mut Vec<(PathBuf, Version)>,
    found: &mut Vec<Recovered>,
) -> Option<Version> {
    let Some((path, version)) = newest else {
        return Some(current);
    };
    if !version.is_newer_than(&current) {
        staged.push((path, version));
        return Some(current);
    }
    let (Some(folder), Some(name)) = (installed.parent(), installed.file_name()) else {
        return None;
    };
    let aside = names::free_set_aside(folder, &name.to_string_lossy(), current.label());
    if let Err(err) = rename(installed, &aside) {
        found.push(Recovered::Warning(format!(
            "{} cannot be put in place of {}: {err}",
            path.display(),
            installed.display()
        )));
        return None;
    }
    if let Err(err) = rename(&path, installed) {
        let mut why = format!(
            "{} cannot be put in place, so the old update {} is kept: {err}",
            path.display(),
            current.label()
        );
        if let Err(err) = rename(&aside, installed) {
            why = format!(
                "{why}; {} cannot be put back either: {err}",
                aside.display()
            );
        }
        found.push(Recovered::Warning(why));
        return None;
    }
    found.push(put_in_place(installed, &version));
    found.push(replaced_by(aside, &version));
    Some(version)
}

fn fill(
    installed: &Path,
    newest: Option<(PathBuf, Version)>,
    set_aside: &mut Vec<(PathBuf, Version)>,
    rename: Rename,
    staged: &mut Vec<(PathBuf, Version)>,
    found: &mut Vec<Recovered>,
) -> Option<Version> {
    let old = take_newest(set_aside);
    let mut reason = "no staged update can take its place".to_owned();
    if let Some((path, version)) = newest {
        if old
            .as_ref()
            .is_some_and(|(_, old)| !version.is_newer_than(old))
        {
            staged.push((path, version));
        } else {
            match rename(&path, installed) {
                Ok(()) => {
                    found.push(put_in_place(installed, &version));
                    set_aside.extend(old);
                    return Some(version);
                }
                Err(err) => {
                    reason = format!("{} cannot be put in place: {err}", path.display());
                    if old.is_none() {
                        found.push(Recovered::Warning(reason));
                        return None;
                    }
                    staged.clear();
                }
            }
        }
    }
    let (aside, version) = old?;
    if let Err(err) = rename(&aside, installed) {
        found.push(Recovered::Warning(format!(
            "{reason}; the old update {} cannot be put back: {err}",
            aside.display()
        )));
        return None;
    }
    found.push(Recovered::Warning(format!(
        "the old update {} was put back as {}: {reason}",
        version.label(),
        installed.display()
    )));
    Some(version)
}

#[cfg(test)]
mod tests;
