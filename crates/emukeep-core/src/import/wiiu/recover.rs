use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::facts::CemuFacts;
use super::installed::{Folder, title_of};
use super::title::installable;
use crate::adapters::WiiuTitleId;
use crate::import::swap::{Held, Updates, Version};

#[derive(Default)]
pub(super) struct WiiuUpdates {
    mlc_titles: Option<PathBuf>,
}

impl WiiuUpdates {
    pub(super) fn of(cemu: &CemuFacts) -> Self {
        Self {
            mlc_titles: Some(cemu.mlc.join("usr/title")),
        }
    }

    fn mlc_high<'a>(&self, folder: &'a Path) -> Option<&'a str> {
        let titles = self.mlc_titles.as_ref()?;
        (folder.parent() == Some(titles))
            .then(|| folder.file_name()?.to_str())
            .flatten()
    }

    fn mlc_id(&self, folder: &Path, name: &str) -> Option<WiiuTitleId> {
        WiiuTitleId::parse(&format!("{}{name}", self.mlc_high(folder)?))
    }
}

impl Updates for WiiuUpdates {
    fn holds(&self, folder: &Path, name: &str) -> bool {
        self.mlc_high(folder).is_none() || self.mlc_id(folder, name).is_some()
    }

    fn title_named(&self, folder: &Path, name: &str) -> Option<String> {
        self.mlc_id(folder, name).map(|id| id.as_str().to_owned())
    }

    fn read(&self, update: &Path) -> Result<Held, String> {
        match title_of(update)? {
            Folder::Title(id, version, _) => Ok(Held {
                title: id.as_str().to_owned(),
                version: Ok(Version::new(
                    vec![u64::from(version)],
                    format!("v{version}"),
                )),
            }),
            Folder::NoTitle | Folder::Other => Err("it holds no title that can be read".to_owned()),
        }
    }
}

pub(super) fn folders(cemu: &CemuFacts) -> (Vec<PathBuf>, Vec<String>) {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let mut problem = |folder: &Path, why: String| {
        problems.push(format!(
            "{} cannot be read, so an interrupted swap there is not seen: {why}",
            folder.display()
        ));
    };
    let titles = cemu.mlc.join("usr/title");
    match subfolders(&titles) {
        Ok(highs) => found.extend(highs.into_iter().filter(|high| is_installable(high))),
        Err(err) => problem(&titles, err.to_string()),
    }
    let mut pending = cemu.game_paths.clone();
    while let Some(folder) = pending.pop() {
        let children = match subfolders(&folder) {
            Ok(children) => children,
            Err(err) => {
                problem(&folder, err.to_string());
                continue;
            }
        };
        for child in children {
            let hidden = child
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'));
            if hidden {
                continue;
            }
            match title_of(&child) {
                Ok(Folder::Other) => pending.push(child),
                Ok(_) => {}
                Err(why) => problem(&child, why),
            }
        }
        found.push(folder);
    }
    found.sort();
    found.dedup();
    (found, problems)
}

fn is_installable(high: &Path) -> bool {
    high.file_name()
        .and_then(|name| WiiuTitleId::parse(&format!("{}00000000", name.to_string_lossy())))
        .is_some_and(|id| installable(&id).is_some())
}

fn subfolders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut found = Vec::new();
    for entry in listing {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}
