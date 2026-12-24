//! When an item of a watch folder may be touched: once nothing in it has changed for a while and
//! it holds no download that is not finished.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::names::{PARTIAL, is_partial};

/// How long nothing in an item must have changed before it is touched.
pub const SETTLE: Duration = Duration::from_secs(20);

/// An item changed within this long ago is still being written: the run waits for it.
pub const WRITING: Duration = Duration::from_secs(10 * 60);

/// What a look at one item found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    /// A file in it, or it, is a download that is not finished.
    pub partial: bool,
    /// The last change to it or anything in it. `None` when something went away while it was read.
    pub newest: Option<SystemTime>,
}

impl Look {
    /// Whether nothing changed for longer than [`SETTLE`] before `now`, and no download is
    /// unfinished. Exactly [`SETTLE`] ago is not yet long enough.
    pub(super) fn settled(&self, now: SystemTime) -> bool {
        !self.partial
            && self
                .newest
                .is_some_and(|newest| now.duration_since(newest).is_ok_and(|age| age > SETTLE))
    }

    /// Whether it changed within [`WRITING`] before `now`: something is still writing it.
    pub(super) fn being_written(&self, now: SystemTime) -> bool {
        self.newest
            .is_some_and(|newest| now.duration_since(newest).is_ok_and(|age| age < WRITING))
    }
}

/// Looks at `path`, and at everything in it when it is a folder (links are looked at, not
/// followed). A sibling of the same name with a partial suffix (`<name>.aria2`, or the `<name>.part`
/// a browser writes into beside the empty file it made first) marks it unfinished too.
pub(super) fn look(path: &Path) -> Look {
    let mut found = Look {
        partial: partial_sibling(path),
        newest: Some(SystemTime::UNIX_EPOCH),
    };
    visit(path, &mut found);
    found
}

fn partial_sibling(path: &Path) -> bool {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    PARTIAL.iter().any(|suffix| {
        let mut sibling = name.to_os_string();
        sibling.push(suffix);
        folder.join(sibling).symlink_metadata().is_ok()
    })
}

fn visit(path: &Path, found: &mut Look) {
    if path
        .file_name()
        .is_some_and(|name| is_partial(&name.to_string_lossy()))
    {
        found.partial = true;
    }
    let Ok(meta) = path.symlink_metadata() else {
        found.newest = None;
        return;
    };
    match (found.newest, meta.modified()) {
        (Some(newest), Ok(modified)) => found.newest = Some(newest.max(modified)),
        (_, Err(_)) => found.newest = None,
        (None, _) => {}
    }
    if !meta.is_dir() {
        return;
    }
    match fs::read_dir(path) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => visit(&entry.path(), found),
                    Err(_) => found.newest = None,
                }
            }
        }
        Err(_) => found.newest = None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;

    fn touched(path: &Path, at: SystemTime) {
        File::open(path)
            .expect("open")
            .set_modified(at)
            .expect("set the time");
    }

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds)
    }

    #[test]
    fn a_file_is_settled_only_after_more_than_the_settle_time() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("a.nsp");
        fs::write(&file, "x").expect("file");
        touched(&file, at(0));
        let found = look(&file);

        assert!(!found.settled(at(19)));
        assert!(
            !found.settled(at(20)),
            "exactly the settle time is not enough"
        );
        assert!(found.settled(at(21)));
        assert!(
            !found.settled(at(0) - Duration::from_secs(5)),
            "a time in the future is no rest"
        );
    }

    #[test]
    fn a_folder_is_as_new_as_the_newest_thing_in_it() {
        let dir = tempfile::tempdir().expect("dir");
        let item = dir.path().join("Game");
        fs::create_dir_all(item.join("data/deep")).expect("tree");
        let deep = item.join("data/deep/pack.bin");
        fs::write(&deep, "x").expect("file");
        for old in [&item, &item.join("data"), &item.join("data/deep")] {
            touched(old, at(0));
        }
        touched(&deep, at(100));

        let found = look(&item);

        assert_eq!(found.newest, Some(at(100)));
        assert!(!found.settled(at(110)));
        assert!(found.settled(at(121)));
    }

    #[test]
    fn a_partial_file_anywhere_in_it_or_a_control_file_beside_it_means_unfinished() {
        let dir = tempfile::tempdir().expect("dir");
        let item = dir.path().join("Game");
        fs::create_dir_all(item.join("inner")).expect("tree");
        fs::write(item.join("inner/pack.bin.part"), "x").expect("file");
        assert!(look(&item).partial);

        let file = dir.path().join("a.nsp");
        fs::write(&file, "x").expect("file");
        assert!(!look(&file).partial);
        fs::write(dir.path().join("a.nsp.aria2"), "x").expect("control file");
        assert!(look(&file).partial);

        // A browser makes the final name empty and writes into `<name>.part` beside it.
        let empty = dir.path().join("b.nsp");
        fs::write(&empty, "").expect("file");
        fs::write(dir.path().join("b.nsp.part"), "x").expect("download");
        assert!(look(&empty).partial);
    }

    #[test]
    fn an_item_is_being_written_for_less_than_ten_minutes_after_its_last_change() {
        let dir = tempfile::tempdir().expect("dir");
        let file = dir.path().join("a.nsp");
        fs::write(&file, "x").expect("file");
        touched(&file, at(0));
        let found = look(&file);

        assert!(found.being_written(at(599)));
        assert!(!found.being_written(at(600)));
    }

    #[test]
    fn something_that_vanishes_is_not_settled() {
        let dir = tempfile::tempdir().expect("dir");
        let found = look(&dir.path().join("gone"));

        assert_eq!(found.newest, None);
        assert!(!found.settled(at(1_000_000)));
        assert!(!found.being_written(at(0)));
    }
}
