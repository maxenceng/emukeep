//! What a tree holds, as the PS4 importer sees it: extracted folders (those holding
//! `sce_sys/param.sfo`) and `.pkg` packages. An extracted folder is one thing: nothing inside it
//! is looked at on its own.

use std::fs;
use std::path::{Path, PathBuf};

use crate::import::sfo::Sfo;

/// What is in a tree.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Contents {
    /// Folders holding `sce_sys/param.sfo`.
    pub folders: Vec<PathBuf>,
    pub packages: Vec<PathBuf>,
}

impl Contents {
    pub(super) fn count(&self) -> usize {
        self.folders.len() + self.packages.len()
    }
}

/// Whether `folder` is an extracted game, update or DLC: it holds `sce_sys/param.sfo`.
pub(super) fn is_extracted(folder: &Path) -> bool {
    folder.join("sce_sys/param.sfo").is_file()
}

fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pkg"))
}

/// Whether `item` holds updates and nothing else: an extracted update, an update package, or a
/// folder of them. It goes after the games. A package whose category cannot be read, and an
/// archive, which cannot be looked into before it is extracted, count as no update.
pub(super) fn is_update_item(item: &Path) -> bool {
    let Ok(found) = contents(item) else {
        return false;
    };
    let update = |category: Option<String>| category.as_deref() == Some("gp");
    found.count() > 0
        && found.folders.iter().all(|folder| {
            update(
                Sfo::read(&folder.join("sce_sys/param.sfo"))
                    .ok()
                    .and_then(|sfo| sfo.category().map(str::to_owned)),
            )
        })
        && found
            .packages
            .iter()
            .all(|package| update(super::package::category(package)))
}

/// What `tree` holds. A folder that cannot be read is the reason, so nothing in it is passed over
/// unsaid.
pub(super) fn contents(tree: &Path) -> Result<Contents, String> {
    let mut found = Contents::default();
    if tree.is_file() {
        if is_package(tree) {
            found.packages.push(tree.to_owned());
        }
        return Ok(found);
    }
    let mut pending = vec![tree.to_owned()];
    while let Some(folder) = pending.pop() {
        if is_extracted(&folder) {
            found.folders.push(folder);
            continue;
        }
        let unreadable =
            |err: std::io::Error| format!("{} cannot be read: {err}", folder.display());
        for entry in fs::read_dir(&folder).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if is_package(&path) {
                found.packages.push(path);
            }
        }
    }
    found.folders.sort();
    found.packages.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(dir: &Path, files: &[&str]) {
        for file in files {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
    }

    #[test]
    fn a_tree_is_sorted_into_extracted_folders_and_packages_and_a_folder_is_not_looked_into() {
        let dir = tempfile::tempdir().unwrap();
        make(
            dir.path(),
            &[
                "Game/sce_sys/param.sfo",
                "Game/inner/Nested.pkg",
                "Dlc/CUSA1/LABEL/sce_sys/param.sfo",
                "a/Update.PKG",
                "notes.txt",
                ".hidden/sce_sys/param.sfo",
                ".hidden.pkg",
            ],
        );

        let found = contents(dir.path()).unwrap();

        assert_eq!(
            found.folders,
            [dir.path().join("Dlc/CUSA1/LABEL"), dir.path().join("Game")]
        );
        assert_eq!(found.packages, [dir.path().join("a/Update.PKG")]);
        assert_eq!(found.count(), 3);
    }

    #[test]
    fn a_tree_that_is_an_extracted_folder_or_a_package_is_that_one_thing() {
        let dir = tempfile::tempdir().unwrap();
        make(dir.path(), &["sce_sys/param.sfo"]);
        assert_eq!(
            contents(dir.path()).unwrap().folders,
            [dir.path().to_owned()]
        );

        let file = tempfile::tempdir().unwrap();
        make(file.path(), &["Game.pkg", "Game.nsp"]);
        assert_eq!(
            contents(&file.path().join("Game.pkg")).unwrap().packages,
            [file.path().join("Game.pkg")]
        );
        assert_eq!(contents(&file.path().join("Game.nsp")).unwrap().count(), 0);
    }
}
