use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::names::{self, set_aside, staged_for, without_number};
use super::version::{Identity, Version};

pub(in crate::import) trait Updates {
    fn is_update_name(&self, folder: &Path, name: &str) -> bool;

    fn title_named(&self, folder: &Path, name: &str) -> Option<String>;

    fn read(&self, update: &Path) -> Result<Identity, String>;
}

#[derive(Default)]
struct Names {
    staged: Vec<PathBuf>,
    set_aside: Vec<(PathBuf, String)>,
}

pub(super) struct Swap {
    pub(super) installed: PathBuf,
    pub(super) title: Option<String>,
    pub(super) staged: Vec<PathBuf>,
    pub(super) set_aside: Vec<(PathBuf, Version)>,
    pub(super) unread: Vec<(PathBuf, String)>,
}

pub(in crate::import) fn superseded_beside(
    folder: &Path,
    read: impl Fn(&Path) -> Result<Identity, String>,
) -> bool {
    let (Some(parent), Some(entry)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let entry = entry.to_string_lossy();
    let Some((name, label)) = set_aside(&entry) else {
        return false;
    };
    let (Ok(beside), Ok(aside)) = (read(&parent.join(name)), read(folder)) else {
        return false;
    };
    let (Ok(newer), Ok(older)) = (beside.version, aside.version) else {
        return false;
    };
    beside.title == aside.title && older.label() == label && newer.is_newer_than(&older)
}

pub(super) fn swaps_in(folder: &Path, updates: &(impl Updates + ?Sized)) -> io::Result<Vec<Swap>> {
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut entries = Vec::new();
    for entry in listing {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() || (kind.is_symlink() && entry.path().is_dir()) {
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
        .filter(|(name, _)| updates.is_update_name(folder, name))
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
    let named = updates.title_named(folder, name);
    let set_aside: Vec<(PathBuf, String, Result<Identity, String>)> = names
        .set_aside
        .into_iter()
        .map(|(path, label)| {
            let read = updates.read(&path);
            (path, label, read)
        })
        .collect();
    let title = named
        .clone()
        .or_else(|| title_at(&installed, updates))
        .or_else(|| {
            names
                .staged
                .iter()
                .find_map(|staged| title_at(staged, updates))
        })
        .or_else(|| {
            let held = set_aside
                .iter()
                .filter(|_| !names.staged.is_empty())
                .find_map(|(_, label, read)| read.as_ref().ok().filter(|one| one.is_at(label)))?;
            Some(held.title.clone())
        });
    let mut swap = Swap {
        installed,
        title,
        staged: names.staged,
        set_aside: Vec::new(),
        unread: Vec::new(),
    };
    for (path, label, read) in set_aside {
        match read.and_then(|one| Ok((one.is_at(&label), one.title, one.version?))) {
            Ok((true, title, version)) if swap.title.as_ref() == Some(&title) => {
                swap.set_aside.push((path, version));
            }
            Ok(_) => {}
            Err(why) if named.is_some() => swap.unread.push((path, why)),
            Err(_) => {}
        }
    }
    let empty = swap.staged.is_empty() && swap.set_aside.is_empty() && swap.unread.is_empty();
    (!empty).then_some(swap)
}

fn title_at(folder: &Path, updates: &(impl Updates + ?Sized)) -> Option<String> {
    updates.read(folder).ok().map(|one| one.title)
}
