use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::names::{self, set_aside, staged_for, without_number};
use super::version::{Held, Version};
use crate::import::pass::{Found, Recovery};

pub(in crate::import) trait Updates {
    fn holds(&self, folder: &Path, name: &str) -> bool;

    fn title_named(&self, folder: &Path, name: &str) -> Option<String>;

    fn read(&self, update: &Path) -> Result<Held, String>;
}

type Rename = fn(&Path, &Path) -> io::Result<()>;

#[derive(Default)]
struct Names {
    staged: Vec<PathBuf>,
    set_aside: Vec<(PathBuf, String)>,
}

struct Swap {
    installed: PathBuf,
    title: Option<String>,
    staged: Vec<PathBuf>,
    set_aside: Vec<(PathBuf, Version)>,
}

pub(in crate::import) fn survey<'a>(
    folders: Vec<PathBuf>,
    mut problems: Vec<String>,
    updates: &(impl Updates + ?Sized),
) -> Option<Recovery<'a>> {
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
    let waiting = !swaps.is_empty();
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
            let mut found: Vec<Found> = problems.into_iter().map(Found::Warning).collect();
            for (swap, judged) in read {
                finish(swap, judged, |from, to| fs::rename(from, to), &mut found);
            }
            found
        }),
    })
}

pub(in crate::import) fn superseded_beside(
    folder: &Path,
    updates: &(impl Updates + ?Sized),
) -> bool {
    let (Some(parent), Some(entry)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let entry = entry.to_string_lossy();
    let Some((name, label)) = set_aside(&entry) else {
        return false;
    };
    let (Ok(beside), Ok(aside)) = (updates.read(&parent.join(name)), updates.read(folder)) else {
        return false;
    };
    let (Ok(newer), Ok(older)) = (beside.version, aside.version) else {
        return false;
    };
    beside.title == aside.title && older.label() == label && newer.is_newer_than(&older)
}

fn swaps_in(folder: &Path, updates: &(impl Updates + ?Sized)) -> io::Result<Vec<Swap>> {
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut entries = Vec::new();
    for entry in listing {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            entries.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    entries.sort();
    let mut by_name: BTreeMap<String, Names> = BTreeMap::new();
    for entry in &entries {
        if let Some((name, label)) = set_aside(entry) {
            let names = by_name.entry(name.to_owned()).or_default();
            names.set_aside.push((folder.join(entry), label.to_owned()));
        }
    }
    for entry in &entries {
        let Some(mut name) = staged_for(entry) else {
            continue;
        };
        let anchored = |name: &str| {
            folder.join(name).exists()
                || by_name
                    .get(name)
                    .is_some_and(|names| !names.set_aside.is_empty())
        };
        let first = without_number(name);
        if !anchored(name) && (anchored(first) || entries.contains(&names::staged(first))) {
            name = first;
        }
        let names = by_name.entry(name.to_owned()).or_default();
        names.staged.push(folder.join(entry));
    }
    Ok(by_name
        .into_iter()
        .filter(|(name, _)| updates.holds(folder, name))
        .filter_map(|(name, names)| swap_of(folder, &name, names, updates))
        .collect())
}

fn swap_of(
    folder: &Path,
    name: &str,
    names: Names,
    updates: &(impl Updates + ?Sized),
) -> Option<Swap> {
    let installed = folder.join(name);
    let title = updates
        .title_named(folder, name)
        .or_else(|| updates.read(&installed).ok().map(|held| held.title))
        .or_else(|| {
            names
                .staged
                .iter()
                .find_map(|staged| updates.read(staged).ok().map(|held| held.title))
        });
    let set_aside: Vec<(PathBuf, Version)> = names
        .set_aside
        .into_iter()
        .filter_map(|(path, label)| {
            let held = updates.read(&path).ok()?;
            let version = held.version.ok()?;
            let ours = title.as_ref().is_some_and(|title| *title == held.title);
            (ours && version.label() == label).then_some((path, version))
        })
        .collect();
    (!names.staged.is_empty() || !set_aside.is_empty()).then_some(Swap {
        installed,
        title,
        staged: names.staged,
        set_aside,
    })
}

struct Judged {
    installed: Option<Result<Held, String>>,
    staged: Vec<(PathBuf, Result<Held, String>)>,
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

fn finish(swap: Swap, judged: Judged, rename: Rename, found: &mut Vec<Found>) {
    let installed = match judged.installed {
        None => None,
        Some(held) => match held.and_then(|held| held.version) {
            Ok(installed) => Some(installed),
            Err(why) => {
                for (staged, _) in judged.staged {
                    found.push(Found::Warning(format!(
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
        let version = held.and_then(|held| match &swap.title {
            Some(title) if *title != held.title => Err("it holds another title".to_owned()),
            _ => held.version,
        });
        match version {
            Ok(version) => staged.push((path, version)),
            Err(why) => found.push(Found::Warning(format!(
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
    let by = format!("update {}", current.label());
    let older = set_aside
        .into_iter()
        .filter(|(_, version)| current.is_newer_than(version));
    found.extend(
        staged
            .into_iter()
            .chain(older)
            .map(|(path, _)| Found::Superseded {
                path,
                by: by.clone(),
            }),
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

fn put_in_place(installed: &Path, version: &Version) -> Found {
    Found::Imported(format!(
        "update {} left by an interrupted run was put in place as {}",
        version.label(),
        installed.display()
    ))
}

fn replace(
    installed: &Path,
    current: Version,
    newest: Option<(PathBuf, Version)>,
    rename: Rename,
    staged: &mut Vec<(PathBuf, Version)>,
    found: &mut Vec<Found>,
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
        found.push(Found::Warning(format!(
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
        found.push(Found::Warning(why));
        return None;
    }
    found.push(put_in_place(installed, &version));
    found.push(Found::Superseded {
        path: aside,
        by: format!("update {}", version.label()),
    });
    Some(version)
}

fn fill(
    installed: &Path,
    newest: Option<(PathBuf, Version)>,
    set_aside: &mut Vec<(PathBuf, Version)>,
    rename: Rename,
    staged: &mut Vec<(PathBuf, Version)>,
    found: &mut Vec<Found>,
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
                        found.push(Found::Warning(reason));
                        return None;
                    }
                    staged.clear();
                }
            }
        }
    }
    let (aside, version) = old?;
    if let Err(err) = rename(&aside, installed) {
        found.push(Found::Warning(format!(
            "{reason}; the old update {} cannot be put back: {err}",
            aside.display()
        )));
        return None;
    }
    found.push(Found::Warning(format!(
        "the old update {} was put back as {}: {reason}",
        version.label(),
        installed.display()
    )));
    Some(version)
}

#[cfg(test)]
mod tests;
