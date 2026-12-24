//! Swapping a program build: the new one is copied beside the install and renamed onto its path,
//! so whatever starts the install sees the old build or the new one and never half of either.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// The kept build's name in an emulator's rollback folder.
const KEPT: &str = "build";

/// Replaces the build at `installed` with `candidate`, keeping the build it replaces in `keep`
/// (the emulator's rollback folder). The candidate stays where it is. Nothing is replaced when
/// `installed` is a link: the link is the user's, and its target may be another install's.
pub fn promote_program(installed: &Path, candidate: &Path, keep: &Path) -> Result<(), String> {
    refuse_link(installed)?;
    fs::create_dir_all(keep).map_err(|err| format!("{}: {err}", keep.display()))?;
    let kept = keep.join(KEPT);
    let part = keep.join(format!("{KEPT}.part"));
    let _ = fs::remove_file(&part);
    // A link costs no room and holds the old bytes once the rename replaces the install's name.
    if fs::hard_link(installed, &part).is_err() {
        fs::copy(installed, &part).map_err(|err| {
            let _ = fs::remove_file(&part);
            format!("the build {} could not be kept: {err}", installed.display())
        })?;
    }
    fs::rename(&part, &kept).map_err(|err| format!("{}: {err}", kept.display()))?;
    replace(installed, candidate)
}

/// Puts the build kept in `keep` back at `installed`. The kept build stays in the store.
pub fn restore_program(installed: &Path, keep: &Path) -> Result<(), String> {
    let kept = keep.join(KEPT);
    if !kept.is_file() {
        return Err(format!("no previous build is kept in {}", keep.display()));
    }
    refuse_link(installed)?;
    replace(installed, &kept)
}

fn refuse_link(installed: &Path) -> Result<(), String> {
    match fs::symlink_metadata(installed) {
        Ok(meta) if meta.is_symlink() => Err(format!(
            "{} is a link: emukeep replaces a build file, not a link the user made",
            installed.display()
        )),
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(format!("{} is not a build file", installed.display())),
        Err(err) => Err(format!("{}: {err}", installed.display())),
    }
}

/// Copies `from` to a temporary file in `installed`'s folder, then renames it onto `installed`:
/// a rename within one folder is atomic, whichever filesystem `from` is on.
fn replace(installed: &Path, from: &Path) -> Result<(), String> {
    let temp = temporary(installed)?;
    let done = fs::copy(from, &temp)
        .map_err(|err| {
            format!(
                "{} could not be copied beside the install: {err}",
                from.display()
            )
        })
        .and_then(|_| {
            let file = fs::File::open(&temp).map_err(|err| err.to_string())?;
            file.sync_all().map_err(|err| err.to_string())?;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o755))
                .map_err(|err| err.to_string())
        })
        .and_then(|()| {
            fs::rename(&temp, installed).map_err(|err| format!("{}: {err}", installed.display()))
        });
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done
}

/// `.<name>.emukeep-new` beside `installed`, emptied of what a run that was killed left.
fn temporary(installed: &Path) -> Result<PathBuf, String> {
    let name = installed
        .file_name()
        .ok_or_else(|| format!("{} names no file", installed.display()))?;
    let temp = installed.with_file_name(format!(".{}.emukeep-new", name.to_string_lossy()));
    match fs::remove_file(&temp) {
        Ok(()) => Ok(temp),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(temp),
        Err(err) => Err(format!("{}: {err}", temp.display())),
    }
}
