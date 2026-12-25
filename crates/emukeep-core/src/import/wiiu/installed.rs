//! Where a title is installed already, in each storage Cemu reads: its MLC (decrypted folders at
//! `usr/title/<hi>/<lo>`) and every game path (NUS dumps and decrypted folders, anywhere below).
//! Cemu uses the highest version it finds in any of them, so an incoming title is judged against
//! all of them, not only the one it would go to.

use std::fs;
use std::path::Path;

use super::place::Installed;
use super::put::entry_named;
use super::title::{from_app_xml, from_tmd};
use crate::adapters::WiiuTitleId;

/// A storage Cemu reads titles from.
#[derive(Debug, Clone, Copy)]
pub(super) enum Storage<'a> {
    Mlc(&'a Path),
    GamePath(&'a Path),
}

impl Storage<'_> {
    /// The title `id` installed here and its version, none when it is not. A folder that cannot
    /// be read is the reason: the title could be in it. A storage that is not there holds nothing,
    /// as Cemu reads nothing from it either.
    pub(super) fn holding(self, id: &WiiuTitleId) -> Result<Option<Installed>, String> {
        match self {
            Self::Mlc(mlc) => in_mlc(mlc, id),
            Self::GamePath(path) if !path.exists() => Ok(None),
            Self::GamePath(path) => in_game_path(path, id, Shape::Any),
        }
    }
}

/// The newest copy of `id` in `storages`. One whose version cannot be read wins, as it may be
/// the newest: the caller keeps it and fails the incoming title.
pub(super) fn newest<'a>(
    storages: impl IntoIterator<Item = Storage<'a>>,
    id: &WiiuTitleId,
) -> Result<Option<Installed>, String> {
    let mut newest: Option<Installed> = None;
    for storage in storages {
        let Some(found) = storage.holding(id)? else {
            continue;
        };
        if found.version.is_err() {
            return Ok(Some(found));
        }
        if newest
            .as_ref()
            .is_none_or(|known| found.version.as_ref().ok() > known.version.as_ref().ok())
        {
            newest = Some(found);
        }
    }
    Ok(newest)
}

/// The title `id` in the MLC at `usr/title/<hi>/<lo>`, its folder found in any case.
pub(super) fn in_mlc(mlc: &Path, id: &WiiuTitleId) -> Result<Option<Installed>, String> {
    let Some(high) = entry_named(&mlc.join("usr/title"), id.high())? else {
        return Ok(None);
    };
    let Some(path) = entry_named(&high, id.low())? else {
        return Ok(None);
    };
    let version = fs::read_to_string(path.join("code/app.xml"))
        .map_err(|err| {
            format!(
                "the installed title {}'s app.xml cannot be read: {err}",
                path.display()
            )
        })
        .and_then(|text| from_app_xml(&text))
        .map(|title| title.version);
    Ok(Some(Installed { path, version }))
}

/// Which titles of a game path a search takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// NUS dumps only: what a NUS dump may replace in place.
    Dump,
    /// NUS dumps and decrypted folders, both of which Cemu reads.
    Any,
}

/// The title `id` anywhere under the game path `root`, as Cemu scans it: a NUS dump (its
/// `title.tmd`) or, unless `shape` takes dumps only, a decrypted folder (its `code/app.xml`). A
/// file that is no title's (too short, or another kind of file) is passed over, and a title's
/// folder is not searched below.
pub(super) fn in_game_path(
    root: &Path,
    id: &WiiuTitleId,
    shape: Shape,
) -> Result<Option<Installed>, String> {
    let mut pending = vec![root.to_owned()];
    while let Some(folder) = pending.pop() {
        match title_of(&folder)? {
            Folder::Title(found, version, found_shape)
                if found == *id && (shape == Shape::Any || found_shape == Shape::Dump) =>
            {
                return Ok(Some(Installed {
                    path: folder,
                    version: Ok(version),
                }));
            }
            Folder::Title(..) | Folder::NoTitle => continue,
            Folder::Other => {}
        }
        let unreadable =
            |err: std::io::Error| format!("{} cannot be read: {err}", folder.display());
        for entry in fs::read_dir(&folder).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type().map_err(unreadable)?.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(None)
}

/// What a folder of a game path is to the search.
enum Folder {
    /// A title's folder, with its id, version and whether it is a dump.
    Title(WiiuTitleId, u32, Shape),
    /// A folder with a `title.tmd` or `code/app.xml` that names no title: not searched below.
    NoTitle,
    /// Any other folder, searched below.
    Other,
}

/// What `folder` is. A file that names it a title but cannot be read is the reason.
fn title_of(folder: &Path) -> Result<Folder, String> {
    let unreadable =
        |path: &Path, err: std::io::Error| format!("{} cannot be read: {err}", path.display());
    let found = |title: Result<super::title::Title, String>, shape: Shape| {
        title.map_or(Folder::NoTitle, |title| {
            Folder::Title(title.id, title.version, shape)
        })
    };
    let tmd = folder.join("title.tmd");
    if tmd.is_file() {
        let bytes = fs::read(&tmd).map_err(|err| unreadable(&tmd, err))?;
        return Ok(found(from_tmd(&bytes), Shape::Dump));
    }
    let app = folder.join("code/app.xml");
    if app.is_file() {
        let text = fs::read_to_string(&app).map_err(|err| unreadable(&app, err))?;
        return Ok(found(from_app_xml(&text), Shape::Any));
    }
    Ok(Folder::Other)
}
