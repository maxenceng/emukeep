//! Whether polkit lets this process update a system Flatpak without a prompt, asked of `pkcheck`.

use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::capped;

/// How long `pkcheck` may take. With no `-u` it never waits for a person, only for polkit on the
/// system bus, and D-Bus itself gives such a call 25 s.
const PKCHECK_WAIT: Duration = Duration::from_secs(30);

/// What polkit answers for an update of a system Flatpak from this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolkitAnswer {
    /// Allowed with no prompt: an active local session, or a process of that user while their
    /// session is active.
    Authorised,
    /// Allowed only after a password, which an unattended update cannot give.
    NeedsPassword,
    /// Not allowed.
    Refused,
}

/// Asks `pkcheck` (the program at `program`) whether this process may run
/// `org.freedesktop.Flatpak.app-update` without a prompt. It changes nothing.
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
