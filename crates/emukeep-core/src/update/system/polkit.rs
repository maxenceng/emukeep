use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::capped;

const PKCHECK_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolkitAnswer {
    Authorised,
    NeedsPassword,
    Refused,
}

pub fn polkit_context(program: &Path) -> Result<PolkitAnswer, String> {
    let output = capped::output(
        Command::new(program).args([
            "--action-id",
            "org.freedesktop.Flatpak.app-update",
            "--process",
            &std::process::id().to_string(),
        ]),
        PKCHECK_WAIT,
    )
    .map_err(|err| {
        if err.kind() == io::ErrorKind::TimedOut {
            format!("{} did not answer: {err}", program.display())
        } else {
            format!("{} cannot be run: {err}", program.display())
        }
    })?;
    match output.status.code() {
        Some(0) => Ok(PolkitAnswer::Authorised),
        Some(2) => Ok(PolkitAnswer::NeedsPassword),
        Some(1 | 3) => Ok(PolkitAnswer::Refused),
        _ => Err(format!(
            "{} could not tell: {}",
            program.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}
