use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::facts::CemuFacts;
use super::installed::{Folder, title_of};
use super::title::installable;
use crate::adapters::WiiuTitleId;
use crate::import::swap::{Identity, Updates, Version};

pub(super) struct WiiuUpdates {
    mlc_titles: PathBuf,
    named_beside: BTreeMap<PathBuf, BTreeSet<String>>,
}

impl WiiuUpdates {
    fn mlc_high<'a>(&self, folder: &'a Path) -> Option<&'a str> {
        (folder.parent() == Some(&self.mlc_titles))
            .then(|| folder.file_name()?.to_str())
            .flatten()
    }

    fn mlc_id(&self, folder: &Path, name: &str) -> Option<WiiuTitleId> {
        WiiuTitleId::parse(&format!("{}{name}", self.mlc_high(folder)?))
    }
}

impl Updates for WiiuUpdates {
    fn is_update_name(&self, folder: &Path, name: &str) -> bool {
        match self.named_beside.get(folder) {
            Some(names) => names.contains(name),
            None => self.mlc_high(folder).is_none() || self.mlc_id(folder, name).is_some(),
        }
    }

    fn title_named(&self, folder: &Path, name: &str) -> Option<String> {
        self.mlc_id(folder, name).map(|id| id.as_str().to_owned())
    }

    fn read(&self, update: &Path) -> Result<Identity, String> {
        identity(update)
    }
}

pub(super) fn identity(update: &Path) -> Result<Identity, String> {
    match title_of(update)? {
        Folder::Title(id, version, _) => Ok(Identity {
            title: id.as_str().to_owned(),
            version: Ok(Version::new(
                vec![u64::from(version)],
                format!("v{version}"),
            )),
        }),
        Folder::NoTitle | Folder::Other => Err("it holds no title that can be read".to_owned()),
    }
}

pub(super) struct Places {
    pub folders: Vec<PathBuf>,
    pub problems: Vec<String>,
    pub updates: WiiuUpdates,
}

pub(super) fn places(cemu: &CemuFacts) -> Places {
    let mlc_titles = cemu.mlc.join("usr/title");
    let mut folders = Vec::new();
    let mut problems = Vec::new();
    let mut problem = |folder: &Path, err: io::Error| {
        problems.push(format!(
            "{} cannot be read, so an interrupted swap there is not seen: {err}",
            folder.display()
        ));
    };
    match subfolders(&mlc_titles, Links::Followed) {
        Ok(highs) => folders.extend(highs.into_iter().filter(|high| is_installable(high))),
        Err(err) => problem(&mlc_titles, err),
    }
    let mut pending = Vec::new();
    let mut named_beside: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for path in &cemu.game_paths {
        let is_title = !matches!(title_of(path), Ok(Folder::Other));
        if !is_title {
            pending.push(path.clone());
        }
        if (is_title || !path.exists())
            && let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        {
            let names = named_beside.entry(parent.to_owned()).or_default();
            names.insert(name.to_string_lossy().into_owned());
        }
    }
    while let Some(folder) = pending.pop() {
        match subfolders(&folder, Links::Left) {
            Ok(children) => pending.extend(children.into_iter().filter(|child| {
                let hidden = child
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'));
                !hidden && matches!(title_of(child), Ok(Folder::Other))
            })),
            Err(err) => problem(&folder, err),
        }
        folders.push(folder);
    }
    named_beside.retain(|parent, _| !folders.contains(parent));
    folders.extend(named_beside.keys().cloned());
    Places {
        folders,
        problems,
        updates: WiiuUpdates {
            mlc_titles,
            named_beside,
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Links {
    Followed,
    Left,
}

fn is_installable(high: &Path) -> bool {
    high.file_name()
        .and_then(|name| WiiuTitleId::parse(&format!("{}00000000", name.to_string_lossy())))
        .is_some_and(|id| installable(&id).is_some())
}

fn subfolders(folder: &Path, links: Links) -> io::Result<Vec<PathBuf>> {
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut found = Vec::new();
    for entry in listing {
        let entry = entry?;
        let kind = entry.file_type()?;
        let followed = kind.is_symlink() && links == Links::Followed;
        if kind.is_dir() || (followed && entry.path().is_dir()) {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}
