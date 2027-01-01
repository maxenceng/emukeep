use super::Backups;
use super::judge::Judged;
use crate::adapters::restore::{self, Backup};

pub(super) enum Unsaved {
    Refused(String),
    Failed(String),
}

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
            return Err(Unsaved::Failed(restore::failed(&before[..=at], &why)));
        }
    }
    Ok(())
}
