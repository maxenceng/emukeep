use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::import::tool::{self, Ran};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Extraction {
    Done,
    Failed(String),
    Interrupted,
}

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
