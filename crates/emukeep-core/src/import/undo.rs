//! What importing one thing changed outside the watch folder, kept so it can be put back: a thing is
//! either fully imported or left as it was.

use std::fs;
use std::path::{Path, PathBuf};

use crate::import::place::{Moved, move_file, move_folder};

/// One change, and how it is put back.
enum Step {
    /// A file this import made: removed.
    Made(PathBuf),
    /// A folder this import made: removed when it is empty again.
    MadeDir(PathBuf),
    /// Something this import moved from `was` to `now`: moved back.
    Moved { now: PathBuf, was: PathBuf },
    /// A file this import rewrote: its bytes put back, or removed when it was not there before.
    Rewrote { path: PathBuf, was: Option<Vec<u8>> },
}

/// The changes of one thing, in the order they were made.
#[derive(Default)]
pub(in crate::import) struct Journal {
    steps: Vec<Step>,
}

impl Journal {
    pub(in crate::import) fn made(&mut self, path: PathBuf) {
        self.steps.push(Step::Made(path));
    }

    pub(in crate::import) fn made_dir(&mut self, path: PathBuf) {
        self.steps.push(Step::MadeDir(path));
    }

    pub(in crate::import) fn moved(&mut self, was: PathBuf, now: PathBuf) {
        self.steps.push(Step::Moved { now, was });
    }

    pub(in crate::import) fn rewrote(&mut self, path: PathBuf, was: Option<Vec<u8>>) {
        self.steps.push(Step::Rewrote { path, was });
    }

    /// Puts every change back, the last first. What cannot be put back is said, one sentence each.
    pub(in crate::import) fn undo(self) -> Vec<String> {
        let mut problems = Vec::new();
        for step in self.steps.into_iter().rev() {
            let (done, what) = match &step {
                Step::Made(path) => (fs::remove_file(path), path),
                Step::MadeDir(path) => (fs::remove_dir(path), path),
                Step::Moved { now, was } => (move_back(now, was), now),
                Step::Rewrote {
                    path,
                    was: Some(bytes),
                } => (fs::write(path, bytes), path),
                Step::Rewrote { path, was: None } => (fs::remove_file(path), path),
            };
            if let Err(err) = done
                && err.kind() != std::io::ErrorKind::NotFound
            {
                problems.push(format!("{} cannot be put back: {err}", what.display()));
            }
        }
        problems
    }
}

/// Moves `now` back to `was` the way it came: renamed on one drive, copied back across two (the
/// watch folder on an SD card, the library on the internal drive), as a move across drives
/// removed its source.
fn move_back(now: &Path, was: &Path) -> std::io::Result<()> {
    let back = match now.symlink_metadata() {
        Ok(meta) if meta.is_dir() => move_folder(now, was, &|| false),
        Ok(_) => move_file(now, was, &|| false),
        Err(err) => return Err(err),
    };
    match back {
        Moved::Done => Ok(()),
        Moved::Failed(why) => Err(std::io::Error::other(why)),
        Moved::Interrupted => Err(std::io::Error::other("it was interrupted")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_is_put_back_the_last_first() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::write(at("list.xml"), "before").unwrap();
        fs::write(at("moved"), "x").unwrap();
        let mut journal = Journal::default();

        fs::write(at("serial.ps3"), "NPUB30133").unwrap();
        journal.made(at("serial.ps3"));
        fs::rename(at("moved"), at("placed")).unwrap();
        journal.moved(at("moved"), at("placed"));
        fs::write(at("list.xml"), "after").unwrap();
        journal.rewrote(at("list.xml"), Some(b"before".to_vec()));
        fs::write(at("new.xml"), "new").unwrap();
        journal.rewrote(at("new.xml"), None);

        assert!(journal.undo().is_empty());
        assert!(!at("serial.ps3").exists());
        assert!(at("moved").exists() && !at("placed").exists());
        assert_eq!(fs::read_to_string(at("list.xml")).unwrap(), "before");
        assert!(!at("new.xml").exists());
    }

    #[test]
    fn a_folder_this_import_made_goes_when_it_is_empty_again_and_stays_when_it_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let (empty, kept) = (dir.path().join("empty"), dir.path().join("kept"));
        let mut journal = Journal::default();
        for made in [&empty, &kept] {
            fs::create_dir(made).unwrap();
            journal.made_dir(made.clone());
        }
        fs::write(kept.join("theirs"), "x").unwrap();

        let problems = journal.undo();

        assert!(!empty.exists());
        assert!(kept.join("theirs").exists());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("kept"), "{problems:?}");
    }

    #[test]
    fn a_move_across_drives_is_copied_back() {
        use std::os::unix::fs::MetadataExt as _;
        // The system's temporary folder, and one beside the build: two drives on a machine whose
        // /tmp is a tmpfs, as on the author's and on most desktops.
        let watch = tempfile::tempdir().unwrap();
        let library =
            tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")).unwrap();
        let two_drives = fs::metadata(watch.path()).unwrap().dev()
            != fs::metadata(library.path()).unwrap().dev();
        let key = watch.path().join("Disc.dkey");
        let folder = watch.path().join("Game");
        fs::write(&key, "0123456789abcdef").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("PARAM.SFO"), "sfo").unwrap();
        let mut journal = Journal::default();
        for (from, to) in [(&key, "Disc.dkey"), (&folder, "Game")] {
            let to = library.path().join(to);
            let moved = if from.is_dir() {
                move_folder(from, &to, &|| false)
            } else {
                move_file(from, &to, &|| false)
            };
            assert_eq!(moved, Moved::Done);
            journal.moved(from.clone(), to);
        }

        assert_eq!(
            journal.undo(),
            Vec::<String>::new(),
            "two drives: {two_drives}"
        );
        assert_eq!(fs::read_to_string(&key).unwrap(), "0123456789abcdef");
        assert_eq!(fs::read_to_string(folder.join("PARAM.SFO")).unwrap(), "sfo");
        assert!(!library.path().join("Disc.dkey").exists());
        assert!(!library.path().join("Game").exists());
    }
}
