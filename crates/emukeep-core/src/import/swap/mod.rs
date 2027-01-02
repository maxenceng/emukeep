mod find;
mod names;
mod recover;
mod version;

use std::fs;
use std::path::{Path, PathBuf};

use super::place::{Moved, free_name, move_folder};
use super::undo::Journal;

pub(in crate::import) use find::{Updates, superseded_beside};
pub(in crate::import) use recover::survey;
pub(in crate::import) use version::{Identity, Version};

pub(in crate::import) enum Stopped {
    Interrupted,
    Failed(String),
}

pub(in crate::import) struct Swapped {
    pub aside: PathBuf,
    pub left: Option<String>,
}

pub(in crate::import) fn put_new(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
    journal: &mut Journal,
) -> Result<Option<String>, Stopped> {
    match move_folder(source, destination, interrupted) {
        Moved::Done(left) => {
            journal.moved(source.to_owned(), destination.to_owned());
            Ok(left)
        }
        Moved::Interrupted => Err(Stopped::Interrupted),
        Moved::Failed(why) => Err(Stopped::Failed(why)),
    }
}

pub(in crate::import) fn put_over(
    source: &Path,
    installed: &Path,
    old: &str,
    interrupted: &dyn Fn() -> bool,
    journal: &mut Journal,
) -> Result<Swapped, Stopped> {
    let parent = installed.parent().unwrap_or(Path::new("."));
    let name = installed
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let staged = parent.join(free_name(parent, &names::staged(&name)));
    let left = put_new(source, &staged, interrupted, journal)?;
    let aside = names::free_set_aside(parent, &name, old);
    let swapped = fs::rename(installed, &aside)
        .map(|()| journal.moved(installed.to_owned(), aside.clone()))
        .and_then(|()| fs::rename(&staged, installed))
        .map(|()| journal.moved(staged.clone(), installed.to_owned()));
    match swapped {
        Ok(()) => Ok(Swapped { aside, left }),
        Err(err) => {
            let left = left.map_or_else(String::new, |left| format!("; {left}"));
            Err(Stopped::Failed(format!(
                "it cannot replace {}: {err}{left}",
                installed.display()
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_that_fails_still_names_what_is_left_of_the_source() {
        if rustix::process::geteuid().is_root() {
            return;
        }
        let library = tempfile::tempdir().expect("dir");
        let downloads = tempfile::tempdir_in("/dev/shm").expect("another drive");
        let source = downloads.path().join("Patch");
        fs::create_dir_all(source.join("data")).expect("dirs");
        fs::write(source.join("data/pack.bin"), "pack").expect("write");
        emukeep_testkit::close_folder(&source.join("data"));

        let stopped = put_over(
            &source,
            &library.path().join("not-there"),
            "01.09",
            &|| false,
            &mut Journal::default(),
        );

        emukeep_testkit::reopen_folder(&downloads.path().join(".emukeep-import-Patch/data"));
        let Err(Stopped::Failed(why)) = stopped else {
            panic!("the installed update is not there, so the swap fails");
        };
        assert!(why.contains(".emukeep-import-Patch"), "{why}");
    }
}
