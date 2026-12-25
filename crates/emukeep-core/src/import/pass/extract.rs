//! Extracting an archive with the user's `7z`, into a scratch folder, with a time limit and a way
//! out when the run is interrupted.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::import::tool::{self, Ran};

/// How an extraction ended.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Extraction {
    /// Every file is in the folder.
    Done,
    /// It did not work, and this is why: `7z`'s last line of complaint.
    Failed(String),
    /// The run was interrupted: `7z` was stopped, and the folder holds whatever it had written.
    Interrupted,
}

/// Runs `program x -y -o<into> <archive>`. `7z` opens the first volume and reads the others
/// beside it.
pub(super) fn extract(
    program: &Path,
    archive: &Path,
    into: &Path,
    wait: Duration,
    interrupted: &dyn Fn() -> bool,
) -> Extraction {
    let mut command = Command::new(program);
    command
        .args(["x", "-y"])
        .arg(format!("-o{}", into.display()))
        .arg(archive);
    match tool::run(command, "7z", wait, interrupted) {
        Ran::Done => Extraction::Done,
        Ran::Failed(why) => Extraction::Failed(why),
        Ran::Interrupted => Extraction::Interrupted,
    }
}
