use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Contents {
    pub packages: Vec<PathBuf>,
    pub licences: Vec<PathBuf>,
    pub edats: Vec<PathBuf>,
    pub drive_games: Vec<PathBuf>,
    pub disc_folders: Vec<PathBuf>,
    pub images: Vec<PathBuf>,
    pub keys: Vec<PathBuf>,
}

impl Contents {
    pub(super) fn games(&self) -> usize {
        self.packages.len() + self.drive_games.len() + self.disc_folders.len() + self.images.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.games() == 0 && self.licences.is_empty() && self.keys.is_empty()
    }
}

pub(super) fn is_disc_folder(folder: &Path) -> bool {
    folder.join("PS3_GAME/PARAM.SFO").is_file()
}

pub(super) fn is_drive_game(folder: &Path) -> bool {
    folder.join("PARAM.SFO").is_file() && folder.join("USRDIR").is_dir()
}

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
