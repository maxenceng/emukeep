//! Changing the files a prune judged: each is copied into the backup folder first, then saved or
//! deleted, and put back from the bytes read before the first change when one fails.

use super::Backups;
use super::judge::Judged;
use crate::adapters::restore::{self, Backup};

/// Why a target's files were not changed.
pub(super) enum Unsaved {
    /// Nothing was changed: a file could not be backed up or read first.
    Refused(String),
    /// A save or a deletion failed after something was changed; what was changed is put back.
    Failed(String),
}

/// Backs up, then changes, every file in `changing`. A file whose backup fails is not changed,
/// and neither is any other of the target's.
pub(super) fn save(
    target: &str,
    changing: &[&Judged],
    backups: &dyn Backups,
) -> Result<(), Unsaved> {
    let paths: Vec<_> = changing
        .iter()
        .map(|done| done.outcome.path.clone())
        .collect();
    backups.keep(target, &paths).map_err(|why| {
        Unsaved::Refused(format!("nothing was changed, as the backup failed: {why}"))
    })?;
    // The bytes of each file, taken before the first change, put a failed run back. A save
    // writes through a link, but a deletion removes the link itself, so that one is kept too.
    let mut before: Vec<Backup> = Vec::new();
    for done in changing {
        before.push(
            restore::backup(&done.outcome.path, done.outcome.deleted).map_err(Unsaved::Refused)?,
        );
    }
    for (at, done) in changing.iter().enumerate() {
        let result = if done.outcome.deleted {
            std::fs::remove_file(&done.outcome.path).map_err(|err| err.to_string())
        } else {
            done.file.file.save().map_err(|err| err.to_string())
        };
        if let Err(why) = result {
            // The change that failed is put back with the ones before it.
            return Err(Unsaved::Failed(restore::failed(&before[..=at], &why)));
        }
    }
    Ok(())
}
