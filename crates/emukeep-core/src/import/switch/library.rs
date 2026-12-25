//! What the library already holds, and what an incoming file means for it: a folder is scanned for
//! the Switch files in it, each with the title id and version its name gives (its ticket gives the
//! title id when its name has none).

use std::fs;
use std::path::{Path, PathBuf};

use super::container;
use super::title::{title_id_in, version_in};
use crate::adapters::SwitchTitleId;

/// The extensions of the files a library holds.
pub(super) const EXTENSIONS: [&str; 4] = ["nsp", "xci", "nsz", "xcz"];

/// The lowercase extension of `path`, when it has one.
pub(super) fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
}

/// A Switch file that is in the library.
#[derive(Debug, Clone)]
pub(super) struct Held {
    pub path: PathBuf,
    pub name: String,
    pub title: Option<SwitchTitleId>,
    pub version: Option<u64>,
    pub size: u64,
}

/// Every Switch file under `folder`, whatever the depth: Eden scans its content folders that way,
/// and ES-DE lists a game in a subfolder. Hidden files and folders are not looked at. A folder or
/// entry that cannot be read is the reason, never taken for one that holds nothing: a file in it
/// could be the one an incoming file would duplicate or replace.
pub(super) fn scan(folder: &Path) -> Result<Vec<Held>, String> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(next) = pending.pop() {
        let unreadable = |err: std::io::Error| format!("{} cannot be read: {err}", next.display());
        for entry in fs::read_dir(&next).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type().map_err(unreadable)?;
            if kind.is_dir() {
                pending.push(path);
                continue;
            }
            let Some(extension) = extension_of(&path).filter(|e| EXTENSIONS.contains(&e.as_str()))
            else {
                continue;
            };
            let title = title_id_in(&name).or_else(|| {
                let xci = extension == "xci" || extension == "xcz";
                (!xci)
                    .then(|| container::inspect(&path, false).ok())
                    .flatten()
                    .and_then(|inspection| inspection.ticket_title)
            });
            found.push(Held {
                size: entry.metadata().map_or(0, |meta| meta.len()),
                version: version_in(&name),
                title,
                name,
                path,
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}
