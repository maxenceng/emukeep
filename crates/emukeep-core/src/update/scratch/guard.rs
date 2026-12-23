//! A promise that the user's own files are as they were: their bytes taken before a probe and
//! compared after it, whatever the probe's result. A build that writes where it was told not to
//! (a sandbox that ignores a redirect) is undone from those bytes, never from a decoded copy.

use std::fs;
use std::path::{Path, PathBuf};

/// The files of the user's a probe must not change, as they were.
pub struct Snapshot {
    /// Each path with its bytes, or `None` where there was no file.
    files: Vec<(PathBuf, Option<Vec<u8>>)>,
    /// The folders taken whole, so a file a build adds to one is found.
    folders: Vec<PathBuf>,
}

impl Snapshot {
    /// The bytes of `paths`, and of every file under a folder among them. The reason, when a file
    /// that is there cannot be read: a probe that could not be undone is not started.
    pub fn take(paths: &[PathBuf]) -> Result<Self, String> {
        let mut files: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
        let mut pending: Vec<PathBuf> = paths.to_vec();
        let mut folders = Vec::new();
        while let Some(path) = pending.pop() {
            if files.iter().any(|(seen, _)| *seen == path) {
                continue;
            }
            match fs::metadata(&path) {
                Ok(meta) if meta.is_dir() => {
                    folders.push(path.clone());
                    let entries = fs::read_dir(&path)
                        .map_err(|err| format!("{} cannot be read: {err}", path.display()))?;
                    pending.extend(entries.filter_map(Result::ok).map(|entry| entry.path()));
                }
                Ok(_) => {
                    let bytes = fs::read(&path)
                        .map_err(|err| format!("{} cannot be read: {err}", path.display()))?;
                    files.push((path, Some(bytes)));
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    files.push((path, None));
                }
                Err(err) => return Err(format!("{} cannot be read: {err}", path.display())),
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
            let now = fs::read(path).ok();
            if now == *before {
                continue;
            }
            let done = match before {
                Some(bytes) => put(path, bytes),
                None => fs::remove_file(path),
            };
            if let Err(err) = done {
                stuck.push(format!("{}: {err}", path.display()));
            }
            changed.push(path.clone());
        }
        for folder in &self.folders {
            for added in files_under(folder) {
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

/// Every file under `dir`, links included, as they are listed.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // A symlink is replaced by the file it was, never written through.
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        fs::remove_file(path)?;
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
}
