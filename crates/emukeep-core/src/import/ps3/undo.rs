//! What importing one thing changed outside the watch folder, kept so it can be put back: a thing is
//! either fully imported or left as it was.

use std::fs;
use std::path::PathBuf;

/// One change, and how it is put back.
enum Step {
    /// A file this import made: removed.
    Made(PathBuf),
    /// Something this import moved from `was` to `now`: moved back.
    Moved { now: PathBuf, was: PathBuf },
    /// A file this import rewrote: its bytes put back, or removed when it was not there before.
    Rewrote { path: PathBuf, was: Option<Vec<u8>> },
}

/// The changes of one thing, in the order they were made.
#[derive(Default)]
pub(super) struct Journal {
    steps: Vec<Step>,
}

impl Journal {
    pub(super) fn made(&mut self, path: PathBuf) {
        self.steps.push(Step::Made(path));
    }

    pub(super) fn moved(&mut self, was: PathBuf, now: PathBuf) {
        self.steps.push(Step::Moved { now, was });
    }

    pub(super) fn rewrote(&mut self, path: PathBuf, was: Option<Vec<u8>>) {
        self.steps.push(Step::Rewrote { path, was });
    }

    /// Puts every change back, the last first. What cannot be put back is said, one sentence each.
    pub(super) fn undo(self) -> Vec<String> {
        let mut problems = Vec::new();
        for step in self.steps.into_iter().rev() {
            let (done, what) = match &step {
                Step::Made(path) => (fs::remove_file(path), path),
                // A rename puts back what a rename moved; a copy across drives is never undone
                // here, as the source of one is only removed once it is whole in place.
                Step::Moved { now, was } => (fs::rename(now, was), now),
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
}
