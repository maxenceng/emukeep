//! What a tree holds, as the Wii U importer sees it: image files (`.wua`, `.wud`, `.wux`,
//! `.wuhb`), decrypted folders (those holding `code/app.xml` and `meta/meta.xml`) and NUS dumps
//! (those holding `title.tmd`). A folder that is one of the last two is one thing: nothing inside
//! it is looked at on its own.

use std::fs;
use std::path::{Path, PathBuf};

/// The extensions of the image files Cemu reads as they are, lowercase.
pub(super) const IMAGES: [&str; 4] = ["wua", "wud", "wux", "wuhb"];

/// What is in a tree.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Contents {
    pub images: Vec<PathBuf>,
    /// Folders holding `code/app.xml` and `meta/meta.xml`.
    pub folders: Vec<PathBuf>,
    /// Folders holding `title.tmd`.
    pub dumps: Vec<PathBuf>,
}

impl Contents {
    pub(super) fn count(&self) -> usize {
        self.images.len() + self.folders.len() + self.dumps.len()
    }
}

fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        IMAGES
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// What `tree` holds. A folder that cannot be read is the reason, so nothing in it is passed over
/// unsaid.
pub(super) fn contents(tree: &Path) -> Result<Contents, String> {
    let mut found = Contents::default();
    if tree.is_file() {
        if is_image(tree) {
            found.images.push(tree.to_owned());
        }
        return Ok(found);
    }
    let mut pending = vec![tree.to_owned()];
    while let Some(folder) = pending.pop() {
        if folder.join("code/app.xml").is_file() && folder.join("meta/meta.xml").is_file() {
            found.folders.push(folder);
            continue;
        }
        if folder.join("title.tmd").is_file() {
            found.dumps.push(folder);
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
            } else if is_image(&path) {
                found.images.push(path);
            }
        }
    }
    found.images.sort();
    found.folders.sort();
    found.dumps.sort();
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
    fn a_tree_is_sorted_into_images_decrypted_folders_and_dumps_and_a_folder_is_not_looked_into() {
        let dir = tempfile::tempdir().unwrap();
        make(
            dir.path(),
            &[
                "Game/code/app.xml",
                "Game/meta/meta.xml",
                "Game/content/inner.wua",
                "Dump/title.tmd",
                "Dump/00000000.app",
                "Dump/nested/code/app.xml",
                "a/Image.WUX",
                "a/Hbl.wuhb",
                "Half/code/app.xml",
                "notes.txt",
                ".hidden/Image.wua",
                ".hidden.wud",
            ],
        );

        let found = contents(dir.path()).unwrap();

        assert_eq!(found.folders, [dir.path().join("Game")]);
        assert_eq!(found.dumps, [dir.path().join("Dump")]);
        assert_eq!(
            found.images,
            [
                dir.path().join("a/Hbl.wuhb"),
                dir.path().join("a/Image.WUX")
            ]
        );
    }

    #[test]
    fn a_tree_that_is_one_image_or_one_folder_is_that_one_thing() {
        let dir = tempfile::tempdir().unwrap();
        make(
            dir.path(),
            &["Game.wua", "Game.nsp", "code/app.xml", "meta/meta.xml"],
        );

        assert_eq!(
            contents(&dir.path().join("Game.wua")).unwrap().images,
            [dir.path().join("Game.wua")]
        );
        assert_eq!(
            contents(&dir.path().join("Game.nsp")).unwrap(),
            Contents::default()
        );
        assert_eq!(
            contents(dir.path()).unwrap().folders,
            [dir.path().to_owned()]
        );
    }
}
