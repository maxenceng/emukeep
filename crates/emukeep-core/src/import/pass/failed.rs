//! The failed folder, `~/Downloads/emu-import-failed/<system>/`: where an item that could not be
//! imported waits for the user, with a number added to a name that is taken.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::super::numbered::numbered;

/// Where the failed folder is, under the user's home.
pub(super) fn root(home: &Path) -> PathBuf {
    home.join("Downloads/emu-import-failed")
}

/// Moves `path` into the failed folder of `system` under `root`, and says where it went.
pub(super) fn move_in(root: &Path, system: &str, path: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} has no name", path.display()))?
        .to_string_lossy()
        .into_owned();
    let folder = root.join(system);
    fs::create_dir_all(&folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    let target = (1..1000)
        .map(|attempt| folder.join(numbered(&name, attempt)))
        .find(|candidate| candidate.symlink_metadata().is_err())
        .ok_or_else(|| format!("no free name for {name} in {}", folder.display()))?;
    move_tree(path, &target).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(target)
}

/// Renames `from` to `to`; across filesystems, copies it whole and removes the original once the
/// copy is complete.
pub(super) fn move_tree(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => copy_then_remove(from, to),
        done => done,
    }
}

fn copy_then_remove(from: &Path, to: &Path) -> io::Result<()> {
    if let Err(err) = copy_tree(from, to) {
        // A copy that did not finish is not what was asked for: the original stays whole.
        let _ = remove_tree(to);
        return Err(err);
    }
    remove_tree(from)
}

fn remove_tree(path: &Path) -> io::Result<()> {
    if path.symlink_metadata()?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = from.symlink_metadata()?;
    if meta.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)
    } else if meta.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::set_permissions(to, meta.permissions())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_then_remove_moves_a_tree_with_its_links_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().expect("dir");
        let from = dir.path().join("Game");
        fs::create_dir_all(from.join("data")).expect("tree");
        fs::write(from.join("data/pack.bin"), "bytes").expect("file");
        std::os::unix::fs::symlink("data/pack.bin", from.join("link")).expect("link");
        let to = dir.path().join("moved");

        copy_then_remove(&from, &to).expect("moved");

        assert!(!from.exists());
        assert_eq!(
            fs::read_to_string(to.join("data/pack.bin")).expect("file"),
            "bytes"
        );
        assert_eq!(
            fs::read_link(to.join("link")).expect("link"),
            Path::new("data/pack.bin")
        );
    }

    #[test]
    fn a_copy_that_cannot_finish_leaves_the_original_whole_and_no_half_copy() {
        let dir = tempfile::tempdir().expect("dir");
        let from = dir.path().join("Game");
        fs::create_dir_all(&from).expect("tree");
        fs::write(from.join("a.bin"), "bytes").expect("file");
        let to = dir.path().join("moved");
        fs::create_dir_all(&to).expect("a folder in the way");

        let err = copy_then_remove(&from, &to).expect_err("cannot copy onto a folder");

        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::read_to_string(from.join("a.bin")).expect("kept"),
            "bytes"
        );
    }
}
