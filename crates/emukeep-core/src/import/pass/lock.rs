//! The lock that keeps two import runs apart: `flock` on a file, which the kernel drops with the
//! process that held it, so a run that was killed leaves nothing behind to clean up.

use std::fs::{self, File};
use std::path::Path;

use rustix::fs::{FlockOperation, flock};
use rustix::io::Errno;

/// A held lock. Dropping it releases it.
#[derive(Debug)]
pub struct Lock {
    file: File,
}

impl Drop for Lock {
    /// Closing the file is not enough: a child forked while the lock was held keeps a copy of the
    /// descriptor until it execs, and the lock lasts as long as any copy. Unlocking frees it for all.
    fn drop(&mut self) {
        // Nothing to do on failure: closing the file is then what releases it.
        let _ = flock(&self.file, FlockOperation::Unlock);
    }
}

impl Lock {
    /// Takes the lock on the file at `path`, making it and its folder when they are not there.
    /// `Ok(None)` when another process holds it; `Err` when the file cannot be opened.
    pub fn try_acquire(path: &Path) -> Result<Option<Self>, String> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
        }
        let file = File::options()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Some(Self { file })),
            Err(Errno::WOULDBLOCK) => Ok(None),
            Err(err) => Err(format!("{} cannot be locked: {err}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child forked while the lock is held has a copy of its descriptor until it execs. A clone
    /// of the file is the same thing without the race.
    #[test]
    fn a_dropped_lock_is_free_while_a_copy_of_its_descriptor_is_still_open() {
        let state = tempfile::tempdir().expect("state");
        let path = state.path().join("import.lock");
        let lock = Lock::try_acquire(&path)
            .expect("no error")
            .expect("the lock is free");
        let copy = lock.file.try_clone().expect("a copy");

        drop(lock);

        assert!(Lock::try_acquire(&path).expect("no error").is_some());
        drop(copy);
    }
}
