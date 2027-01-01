use std::fs::{self, File};
use std::path::Path;

use rustix::fs::{FlockOperation, flock};
use rustix::io::Errno;

#[derive(Debug)]
pub struct Lock {
    file: File,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = flock(&self.file, FlockOperation::Unlock);
    }
}

impl Lock {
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
