//! Putting a file or a folder in the library: renamed into place when the destination is on the
//! same filesystem, else copied under a hidden name beside it and renamed once whole, so the library
//! never holds half of one.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use super::numbered::numbered;

/// How a move ended.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::import) enum Moved {
    Done,
    /// The run was interrupted: nothing is left in the destination folder, and the source is
    /// where it was.
    Interrupted,
    Failed(String),
}

/// The first of `name`, `name (2)`, `name (3)`... that is not taken in `folder`.
pub(in crate::import) fn free_name(folder: &Path, name: &str) -> String {
    (1..)
        .map(|attempt| numbered(name, attempt))
        .find(|candidate| folder.join(candidate).symlink_metadata().is_err())
        .unwrap_or_else(|| name.to_owned())
}

/// Moves `source` to `destination`, which is not there yet.
pub(in crate::import) fn move_file(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Moved {
    match fs::rename(source, destination) {
        Ok(()) => Moved::Done,
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_then_remove(source, destination, interrupted)
        }
        Err(err) => Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        )),
    }
}

/// Moves the folder `source` to `destination`, which is not there yet. A link inside it is copied
/// as a link.
pub(in crate::import) fn move_folder(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Moved {
    match fs::rename(source, destination) {
        Ok(()) => Moved::Done,
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_folder_then_remove(source, destination, interrupted)
        }
        Err(err) => Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        )),
    }
}

fn copy_folder_then_remove(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Moved {
    let partial = partial_of(destination);
    match copy_tree(source, &partial, interrupted) {
        Ok(true) => {}
        Ok(false) => {
            let _ = fs::remove_dir_all(&partial);
            return Moved::Interrupted;
        }
        Err(err) => {
            let _ = fs::remove_dir_all(&partial);
            return Moved::Failed(format!(
                "it cannot be copied to {}: {err}",
                destination.display()
            ));
        }
    }
    if let Err(err) = fs::rename(&partial, destination) {
        let _ = fs::remove_dir_all(&partial);
        return Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        ));
    }
    if let Err(err) = fs::remove_dir_all(source) {
        return Moved::Failed(format!(
            "it was copied to {} but its source cannot be removed: {err}",
            destination.display()
        ));
    }
    Moved::Done
}

/// Copies the folder `source` to `to`, which is made; whether it finished.
fn copy_tree(source: &Path, to: &Path, interrupted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let (from, into) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        let finished = if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&from)?, &into)?;
            true
        } else if kind.is_dir() {
            copy_tree(&from, &into, interrupted)?
        } else {
            copy(&from, &into, interrupted)?
        };
        if !finished {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The hidden name a copy is written under, in the folder it is going to.
fn partial_of(destination: &Path) -> PathBuf {
    let name = destination
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    destination.with_file_name(format!(".emukeep-{name}.partial"))
}

fn copy_then_remove(source: &Path, destination: &Path, interrupted: &dyn Fn() -> bool) -> Moved {
    let partial = partial_of(destination);
    let copied = copy(source, &partial, interrupted);
    match copied {
        Ok(true) => {}
        Ok(false) => {
            let _ = fs::remove_file(&partial);
            return Moved::Interrupted;
        }
        Err(err) => {
            let _ = fs::remove_file(&partial);
            return Moved::Failed(format!(
                "it cannot be copied to {}: {err}",
                destination.display()
            ));
        }
    }
    if let Err(err) = fs::rename(&partial, destination) {
        let _ = fs::remove_file(&partial);
        return Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        ));
    }
    // Whole in the library: the source is only a copy now.
    if let Err(err) = fs::remove_file(source) {
        return Moved::Failed(format!(
            "it was copied to {} but its source cannot be removed: {err}",
            destination.display()
        ));
    }
    Moved::Done
}

/// Copies `source` to `to` in pieces, looking at `interrupted` between them; whether it finished.
fn copy(source: &Path, to: &Path, interrupted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    let mut from = File::open(source)?;
    let mut into = File::create_new(to)?;
    let mut piece = vec![0u8; 8 << 20];
    loop {
        if interrupted() {
            return Ok(false);
        }
        let read = from.read(&mut piece)?;
        if read == 0 {
            into.sync_all()?;
            return Ok(true);
        }
        into.write_all(&piece[..read])?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_the_first_free_number() {
        let dir = tempfile::tempdir().expect("dir");
        assert_eq!(free_name(dir.path(), "a.nsp"), "a.nsp");
        fs::write(dir.path().join("a.nsp"), "").expect("write");
        assert_eq!(free_name(dir.path(), "a.nsp"), "a (2).nsp");
        fs::write(dir.path().join("a (2).nsp"), "").expect("write");
        assert_eq!(free_name(dir.path(), "a.nsp"), "a (3).nsp");
    }

    #[test]
    fn a_copy_is_whole_before_it_is_in_place_and_the_source_is_gone() {
        let dir = tempfile::tempdir().expect("dir");
        let (source, destination) = (dir.path().join("s.nsp"), dir.path().join("d.nsp"));
        fs::write(&source, vec![7u8; 20 << 20]).expect("write");

        let moved = copy_then_remove(&source, &destination, &|| false);

        assert_eq!(moved, Moved::Done);
        assert_eq!(fs::metadata(&destination).expect("there").len(), 20 << 20);
        assert!(!source.exists());
        assert!(!partial_of(&destination).exists());
    }

    #[test]
    fn an_interrupted_copy_leaves_nothing_in_the_destination_and_the_source_whole() {
        let dir = tempfile::tempdir().expect("dir");
        let (source, destination) = (dir.path().join("s.nsp"), dir.path().join("d.nsp"));
        fs::write(&source, vec![7u8; 20 << 20]).expect("write");
        let asked = std::cell::Cell::new(0);
        let interrupted = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };

        let moved = copy_then_remove(&source, &destination, &interrupted);

        assert_eq!(moved, Moved::Interrupted);
        assert!(!destination.exists());
        assert!(
            !partial_of(&destination).exists(),
            "the partial copy is removed"
        );
        assert_eq!(fs::metadata(&source).expect("there").len(), 20 << 20);
    }

    #[test]
    fn a_folder_copy_is_whole_before_it_is_in_place_links_stay_links_and_the_source_is_gone() {
        let dir = tempfile::tempdir().expect("dir");
        let (source, destination) = (dir.path().join("Game"), dir.path().join("Game.ps3"));
        fs::create_dir_all(source.join("PS3_GAME/USRDIR")).expect("dirs");
        fs::write(source.join("PS3_GAME/USRDIR/EBOOT.BIN"), "SCE\0").expect("write");
        std::os::unix::fs::symlink("USRDIR/EBOOT.BIN", source.join("PS3_GAME/link")).expect("link");

        let moved = copy_folder_then_remove(&source, &destination, &|| false);

        assert_eq!(moved, Moved::Done);
        assert_eq!(
            fs::read(destination.join("PS3_GAME/USRDIR/EBOOT.BIN")).expect("there"),
            b"SCE\0"
        );
        assert_eq!(
            fs::read_link(destination.join("PS3_GAME/link")).expect("a link"),
            Path::new("USRDIR/EBOOT.BIN")
        );
        assert!(!source.exists());
        assert!(!partial_of(&destination).exists());
    }

    #[test]
    fn an_interrupted_folder_copy_leaves_nothing_in_the_destination_and_the_source_whole() {
        let dir = tempfile::tempdir().expect("dir");
        let (source, destination) = (dir.path().join("Game"), dir.path().join("Game.ps3"));
        fs::create_dir_all(source.join("PS3_GAME")).expect("dirs");
        fs::write(source.join("PS3_GAME/A"), vec![1u8; 20 << 20]).expect("write");
        let asked = std::cell::Cell::new(0);
        let interrupted = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };

        let moved = copy_folder_then_remove(&source, &destination, &interrupted);

        assert_eq!(moved, Moved::Interrupted);
        assert!(!destination.exists());
        assert!(!partial_of(&destination).exists());
        assert_eq!(
            fs::metadata(source.join("PS3_GAME/A"))
                .expect("there")
                .len(),
            20 << 20
        );
    }

    #[test]
    fn a_folder_is_renamed_into_place_on_the_same_filesystem() {
        let dir = tempfile::tempdir().expect("dir");
        let (source, destination) = (dir.path().join("Game"), dir.path().join("Game.ps3"));
        fs::create_dir_all(source.join("PS3_GAME")).expect("dirs");

        assert_eq!(move_folder(&source, &destination, &|| false), Moved::Done);
        assert!(destination.join("PS3_GAME").is_dir());
        assert!(!source.exists());
    }

    #[test]
    fn a_copy_that_cannot_be_written_is_removed_and_reported() {
        let dir = tempfile::tempdir().expect("dir");
        let source = dir.path().join("s.nsp");
        fs::write(&source, "bytes").expect("write");

        let moved = copy_then_remove(&source, &dir.path().join("missing/d.nsp"), &|| false);

        assert!(matches!(moved, Moved::Failed(_)), "{moved:?}");
        assert!(source.exists());
    }
}
