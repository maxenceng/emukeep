//! What a tree holds, as the PS3 importer sees it: packages, licences, games laid out as on the
//! drive (`PARAM.SFO` and `USRDIR/`), disc folders (`PS3_GAME/PARAM.SFO`), disc images and their
//! disc keys. A game folder is one thing: nothing inside it is looked at on its own.

use std::fs;
use std::path::{Path, PathBuf};

/// The lowercase extension of `path`, when it has one.
pub(super) fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
}

/// What is in a tree.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Contents {
    pub packages: Vec<PathBuf>,
    /// The `.rap` files: given to RPCS3 with the packages, or copied on their own when there is
    /// none.
    pub licences: Vec<PathBuf>,
    /// The `.edat` files, given to RPCS3 with the packages.
    pub edats: Vec<PathBuf>,
    /// Games laid out as on the drive, installed by moving them into `dev_hdd0/game`.
    pub drive_games: Vec<PathBuf>,
    pub disc_folders: Vec<PathBuf>,
    pub images: Vec<PathBuf>,
    pub keys: Vec<PathBuf>,
}

impl Contents {
    /// How many games the tree holds, which says whether one may take the tree's own name: each
    /// package, game folder and image counts, licences and keys do not.
    pub(super) fn games(&self) -> usize {
        self.packages.len() + self.drive_games.len() + self.disc_folders.len() + self.images.len()
    }

    /// Whether nothing at all was found.
    pub(super) fn is_empty(&self) -> bool {
        self.games() == 0 && self.licences.is_empty() && self.keys.is_empty()
    }
}

/// Whether `folder` is a disc folder: it holds `PS3_GAME/PARAM.SFO`.
pub(super) fn is_disc_folder(folder: &Path) -> bool {
    folder.join("PS3_GAME/PARAM.SFO").is_file()
}

/// Whether `folder` is a game laid out as on the drive: `PARAM.SFO` beside `USRDIR/`.
pub(super) fn is_drive_game(folder: &Path) -> bool {
    folder.join("PARAM.SFO").is_file() && folder.join("USRDIR").is_dir()
}

/// What `tree` holds. A folder that cannot be read is the reason, so nothing in it is passed over
/// unsaid.
pub(super) fn contents(tree: &Path) -> Result<Contents, String> {
    let mut found = Contents::default();
    if tree.is_file() {
        sort_file(tree, &mut found);
        return Ok(found);
    }
    let mut pending = vec![tree.to_owned()];
    while let Some(folder) = pending.pop() {
        if is_disc_folder(&folder) {
            found.disc_folders.push(folder);
            continue;
        }
        if is_drive_game(&folder) {
            found.drive_games.push(folder);
            continue;
        }
        let unreadable =
            |err: std::io::Error| format!("{} cannot be read: {err}", folder.display());
        let mut entries: Vec<PathBuf> = Vec::new();
        for entry in fs::read_dir(&folder).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            if !entry.file_name().to_string_lossy().starts_with('.') {
                entries.push(entry.path());
            }
        }
        entries.sort();
        for path in entries.into_iter().rev() {
            if path.is_dir() {
                pending.push(path);
            } else {
                sort_file(&path, &mut found);
            }
        }
    }
    for list in [
        &mut found.packages,
        &mut found.licences,
        &mut found.edats,
        &mut found.drive_games,
        &mut found.disc_folders,
        &mut found.images,
        &mut found.keys,
    ] {
        list.sort();
    }
    Ok(found)
}

fn sort_file(path: &Path, found: &mut Contents) {
    let list = match extension_of(path).as_deref() {
        Some("pkg") => &mut found.packages,
        Some("rap") => &mut found.licences,
        Some("edat") => &mut found.edats,
        Some("iso") => &mut found.images,
        Some("dkey") => &mut found.keys,
        _ => return,
    };
    list.push(path.to_owned());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_sorted_by_kind_and_a_game_folder_is_not_looked_into() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        for file in [
            "a/Game.pkg",
            "a/Game.RAP",
            "a/Game.edat",
            "b/Disc/PS3_GAME/PARAM.SFO",
            "b/Disc/PS3_GAME/USRDIR/x.pkg",
            "c/HDD/PARAM.SFO",
            "Game.iso",
            "Game.dkey",
            "notes.txt",
            ".hidden.pkg",
        ] {
            fs::create_dir_all(at(file).parent().unwrap()).unwrap();
            fs::write(at(file), "").unwrap();
        }
        fs::create_dir_all(at("c/HDD/USRDIR")).unwrap();

        let found = contents(dir.path()).unwrap();

        assert_eq!(found.packages, [at("a/Game.pkg")]);
        assert_eq!(found.licences, [at("a/Game.RAP")]);
        assert_eq!(found.edats, [at("a/Game.edat")]);
        assert_eq!(found.disc_folders, [at("b/Disc")]);
        assert_eq!(found.drive_games, [at("c/HDD")]);
        assert_eq!(found.images, [at("Game.iso")]);
        assert_eq!(found.keys, [at("Game.dkey")]);
        assert_eq!(found.games(), 4);
    }

    #[test]
    fn a_tree_that_is_a_game_folder_is_that_game() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("PS3_GAME")).unwrap();
        fs::write(dir.path().join("PS3_GAME/PARAM.SFO"), "").unwrap();

        assert_eq!(
            contents(dir.path()).unwrap().disc_folders,
            [dir.path().to_owned()]
        );
    }
}
