//! The lock that keeps two import runs apart: `flock` on a file, which the kernel drops with the
//! process that held it, so a run that was killed leaves nothing behind to clean up.

use std::fs::{self, File};
use std::path::Path;

use rustix::fs::{FlockOperation, flock};
use rustix::io::Errno;

/// A held lock. Dropping it releases it.
#[derive(Debug)]
pub struct Lock {
    _file: File,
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
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(Errno::WOULDBLOCK) => Ok(None),
            Err(err) => Err(format!("{} cannot be locked: {err}", path.display())),
        }
    }
}
