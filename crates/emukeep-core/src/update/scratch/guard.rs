//! A promise that the user's own files are as they were: their bytes taken before a probe and
//! compared after it, whatever the probe's result. A build that writes where it was told not to
//! (a sandbox that ignores a redirect) is undone from those bytes, never from a decoded copy.

use std::fs;
use std::path::{Path, PathBuf};

/// What one path of the user's was.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Was {
    Missing,
    File(Vec<u8>),
    /// A link to a folder: kept as the link it is, never followed into, so the folder it points
    /// at is not taken as files a build added.
    FolderLink(PathBuf),
}

/// The files of the user's a probe must not change, as they were.
pub struct Snapshot {
    files: Vec<(PathBuf, Was)>,
    /// The folders taken whole, so a file a build adds to one is found.
    folders: Vec<PathBuf>,
}

impl Snapshot {
    /// The bytes of `paths`, and of every file under a folder among them. The reason, when a file
    /// that is there cannot be read: a probe that could not be undone is not started.
    pub fn take(paths: &[PathBuf]) -> Result<Self, String> {
        let mut files: Vec<(PathBuf, Was)> = Vec::new();
        let unreadable =
            |path: &Path, err: std::io::Error| format!("{} cannot be read: {err}", path.display());
        let mut pending: Vec<PathBuf> = paths.to_vec();
        let mut folders = Vec::new();
        while let Some(path) = pending.pop() {
            if files.iter().any(|(seen, _)| *seen == path) {
                continue;
            }
            // A path the probe was given is followed when it is a link; one found inside a folder
            // is kept as the link it is.
            let given = paths.contains(&path);
            let link = fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink());
            match fs::metadata(&path) {
                Ok(meta) if meta.is_dir() && link && !given => {
                    let target = fs::read_link(&path).map_err(|err| unreadable(&path, err))?;
                    files.push((path, Was::FolderLink(target)));
                }
                Ok(meta) if meta.is_dir() => {
                    folders.push(path.clone());
                    for entry in fs::read_dir(&path).map_err(|err| unreadable(&path, err))? {
                        pending.push(entry.map_err(|err| unreadable(&path, err))?.path());
                    }
                }
                Ok(_) => {
                    let bytes = fs::read(&path).map_err(|err| unreadable(&path, err))?;
                    files.push((path, Was::File(bytes)));
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    files.push((path, Was::Missing));
                }
                Err(err) => return Err(unreadable(&path, err)),
            }
        }
        Ok(Self { files, folders })
    }

    /// Puts back every file that is not as it was and returns them. The reason, when one could not
    /// be put back.
    pub fn restore(&self) -> Result<Vec<PathBuf>, String> {
        let mut changed = Vec::new();
        let mut stuck = Vec::new();
        for (path, before) in &self.files {
            // A path that cannot be read is not taken as unchanged: it is put back.
            let now = now(path, before).unwrap_or_default();
            if now.as_ref() == Some(before) {
                continue;
            }
            let done = match before {
                Was::File(bytes) => put(path, bytes),
                Was::Missing => remove(path),
                Was::FolderLink(target) => {
                    remove(path).and_then(|()| std::os::unix::fs::symlink(target, path))
                }
            };
            if let Err(err) = done {
                stuck.push(format!("{}: {err}", path.display()));
            }
            changed.push(path.clone());
        }
        for folder in &self.folders {
            let (found, unlisted) = files_under(folder);
            for (dir, err) in unlisted {
                stuck.push(format!("{} cannot be listed: {err}", dir.display()));
                changed.push(dir);
            }
            for added in found {
                if !self.files.iter().any(|(known, _)| *known == added) {
                    match fs::remove_file(&added) {
                        Ok(()) => {}
                        Err(err) => stuck.push(format!("{}: {err}", added.display())),
                    }
                    changed.push(added);
                }
            }
        }
        if stuck.is_empty() {
            Ok(changed)
        } else {
            Err(format!("could not be put back: {}", stuck.join("; ")))
        }
    }
}

/// What `path` is now, as [`Was`] knows it: `None` for what it never was (a folder where a file
/// was). The error when it cannot be read, which is never taken as missing.
fn now(path: &Path, before: &Was) -> std::io::Result<Option<Was>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Some(Was::Missing)),
        Err(err) => return Err(err),
    };
    if let Was::FolderLink(_) = before {
        return meta
            .file_type()
            .is_symlink()
            .then(|| fs::read_link(path).map(Was::FolderLink))
            .transpose();
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(Was::File(bytes))),
        Err(err) if err.kind() == std::io::ErrorKind::IsADirectory => Ok(None),
        // A dangling link reads as missing, as it did when taken.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Some(Was::Missing)),
        Err(err) => Err(err),
    }
}

/// Takes away what is at `path`, a folder a build made included.
fn remove(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Every file under `dir`, links included and never followed, as they are listed; and each folder
/// that could not be listed, with why.
fn files_under(dir: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, std::io::Error)>) {
    let mut found = Vec::new();
    let mut unlisted = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(next) = pending.pop() {
        let entries = match fs::read_dir(&next) {
            Ok(entries) => entries,
            Err(err) => {
                unlisted.push((next, err));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    unlisted.push((next.clone(), err));
                    continue;
                }
            };
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    (found, unlisted)
}

fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // A symlink is replaced by the file it was, never written through; a folder made where the
    // file was goes too.
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink() || meta.is_dir()) {
        remove(path)?;
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_created_in_a_folder_that_was_taken_is_removed_and_reported() {
        let dir = tempfile::tempdir().expect("dir");
        let keys = dir.path().join("keys");
        fs::create_dir_all(keys.join("sub")).expect("mkdir");
        fs::write(keys.join("prod.keys"), "k").expect("write");
        let snapshot = Snapshot::take(std::slice::from_ref(&keys)).expect("taken");

        fs::write(keys.join("leak.keys"), "new").expect("write");
        fs::write(keys.join("sub/deep.keys"), "new").expect("write");
        let undone = snapshot.restore().expect("restored");

        assert_eq!(undone.len(), 2, "{undone:?}");
        assert!(!keys.join("leak.keys").exists() && !keys.join("sub/deep.keys").exists());
        assert_eq!(
            fs::read_to_string(keys.join("prod.keys")).expect("read"),
            "k"
        );
    }

    #[test]
    fn a_changed_a_created_and_a_deleted_file_are_each_put_back_from_their_bytes() {
        let dir = tempfile::tempdir().expect("dir");
        let changed = dir.path().join("a.ini");
        let deleted = dir.path().join("sub/b.ini");
        let created = dir.path().join("c.ini");
        fs::create_dir_all(deleted.parent().expect("parent")).expect("mkdir");
        fs::write(&changed, [0xff, 0x00, b'x']).expect("write");
        fs::write(&deleted, "b").expect("write");
        let snapshot = Snapshot::take(&[changed.clone(), dir.path().join("sub"), created.clone()])
            .expect("taken");

        fs::write(&changed, "other").expect("write");
        fs::remove_file(&deleted).expect("remove");
        fs::write(&created, "new").expect("write");
        let mut undone = snapshot.restore().expect("restored");
        undone.sort();

        assert_eq!(undone.len(), 3);
        assert_eq!(fs::read(&changed).expect("read"), [0xff, 0x00, b'x']);
        assert_eq!(fs::read_to_string(&deleted).expect("read"), "b");
        assert!(!created.exists());
        assert!(
            snapshot.restore().expect("restored").is_empty(),
            "nothing left to undo"
        );
    }

    #[test]
    fn a_link_to_a_folder_inside_a_taken_folder_is_left_as_it_is() {
        let dir = tempfile::tempdir().expect("dir");
        let keys = dir.path().join("keys");
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir_all(&keys).expect("mkdir");
        fs::create_dir_all(&elsewhere).expect("mkdir");
        fs::write(elsewhere.join("title.keys"), "t").expect("write");
        std::os::unix::fs::symlink(&elsewhere, keys.join("sub")).expect("link");
        let snapshot = Snapshot::take(std::slice::from_ref(&keys)).expect("taken");

        let undone = snapshot.restore().expect("restored");

        assert!(undone.is_empty(), "{undone:?}");
        assert_eq!(fs::read_link(keys.join("sub")).expect("link"), elsewhere);
        assert!(elsewhere.join("title.keys").exists());
    }

    #[test]
    fn a_link_to_a_folder_pointed_elsewhere_is_put_back() {
        let dir = tempfile::tempdir().expect("dir");
        let keys = dir.path().join("keys");
        let (one, two) = (dir.path().join("one"), dir.path().join("two"));
        for folder in [&keys, &one, &two] {
            fs::create_dir_all(folder).expect("mkdir");
        }
        std::os::unix::fs::symlink(&one, keys.join("sub")).expect("link");
        let snapshot = Snapshot::take(std::slice::from_ref(&keys)).expect("taken");

        fs::remove_file(keys.join("sub")).expect("unlink");
        std::os::unix::fs::symlink(&two, keys.join("sub")).expect("link");
        let undone = snapshot.restore().expect("restored");

        assert_eq!(undone, vec![keys.join("sub")]);
        assert_eq!(fs::read_link(keys.join("sub")).expect("link"), one);
    }

    #[test]
    fn a_folder_or_an_unreadable_file_where_there_was_none_is_not_taken_as_missing() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("dir");
        let folder = dir.path().join("a.ini");
        let locked = dir.path().join("b.ini");
        let snapshot = Snapshot::take(&[folder.clone(), locked.clone()]).expect("taken");

        fs::create_dir_all(folder.join("inside")).expect("mkdir");
        fs::write(&locked, "new").expect("write");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");
        let mut undone = snapshot.restore().expect("restored");
        undone.sort();

        assert_eq!(undone, vec![folder.clone(), locked.clone()]);
        assert!(!folder.exists() && !locked.exists());
    }

    #[test]
    fn a_folder_made_where_a_file_was_is_replaced_by_the_file() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("a.ini");
        fs::write(&file, "a").expect("write");
        let snapshot = Snapshot::take(std::slice::from_ref(&file)).expect("taken");

        fs::remove_file(&file).expect("remove");
        fs::create_dir_all(file.join("inside")).expect("mkdir");
        let undone = snapshot.restore().expect("restored");

        assert_eq!(undone, vec![file.clone()]);
        assert_eq!(fs::read_to_string(&file).expect("read"), "a");
    }
}
