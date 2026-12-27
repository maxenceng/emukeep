//! The first runs that failed, kept so that `launch` does not wait for the same failure before
//! every game: one file per target in emukeep's state folder, holding why.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Failed {
    root: PathBuf,
}

impl Failed {
    /// The record in `state`, emukeep's state folder.
    pub fn at(state: &Path) -> Self {
        Self {
            root: state.join("first-run-failed"),
        }
    }

    /// Why the last first run of `target` failed; `None` when none did, or the record cannot be
    /// read: it is then tried again.
    pub fn why(&self, target: &str) -> Option<String> {
        fs::read_to_string(self.root.join(target)).ok()
    }

    pub fn remember(&self, target: &str, why: &str) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        fs::write(self.root.join(target), why)
    }

    pub fn forget(&self, target: &str) -> io::Result<()> {
        match fs::remove_file(self.root.join(target)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }
}
