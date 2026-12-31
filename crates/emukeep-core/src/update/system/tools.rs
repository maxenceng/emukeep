//! What a probe needs from the machine, asked of it: gamescope with a headless backend, a Flatpak
//! new enough to run an app folder, and the room a candidate takes.

use std::io;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use crate::capped;

/// How long `gamescope --help` may take.
const HELP_WAIT: Duration = Duration::from_secs(10);
/// How long `--version` may take: it does no work, so this is room for a cold start off a slow disk.
const VERSION_WAIT: Duration = Duration::from_secs(10);

/// Whether `gamescope` is installed and has `--backend headless`. The reason when it does not.
pub fn gamescope_headless() -> Result<(), String> {
    let output = capped::output(Command::new("gamescope").arg("--help"), HELP_WAIT)
        .map_err(|err| format!("gamescope cannot be run: {err}"))?;
    let help = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if help.contains("headless") {
        Ok(())
    } else {
        Err("this gamescope has no headless backend (--backend headless)".to_owned())
    }
}

/// Whether `ostree` runs, which a Flatpak candidate needs to be checked out. The reason when it
/// does not.
pub fn ostree_available() -> Result<(), String> {
    ostree_runs("ostree", VERSION_WAIT)
}

fn ostree_runs(program: &str, limit: Duration) -> Result<(), String> {
    let output = version_of(program, limit)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("{program} --version ended with {}", output.status))
    }
}

/// What `program --version` gave, or why there is no answer.
fn version_of(program: &str, limit: Duration) -> Result<Output, String> {
    capped::output(Command::new(program).arg("--version"), limit).map_err(|err| {
        if err.kind() == io::ErrorKind::TimedOut {
            format!("{program} --version: {err}")
        } else {
            format!("{program} cannot be run: {err}")
        }
    })
}

/// The version `flatpak --version` prints, as its numbers.
pub fn flatpak_version() -> Result<Vec<u64>, String> {
    let output = version_of("flatpak", VERSION_WAIT)?;
    parse_flatpak(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "flatpak printed no version".to_owned())
}

/// The numbers of `Flatpak 1.14.10`.
pub fn parse_flatpak(text: &str) -> Option<Vec<u64>> {
    let number = text.split_whitespace().last()?;
    let parts: Option<Vec<u64>> = number.split('.').map(|part| part.parse().ok()).collect();
    parts.filter(|parts| !parts.is_empty())
}

/// The bytes free for the user on the filesystem `path` is on.
pub fn free_space(path: &Path) -> Result<u64, String> {
    let stat = rustix::fs::statvfs(path).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{ostree_runs, parse_flatpak};

    #[test]
    fn an_ostree_that_cannot_be_run_is_the_reason() {
        let why = ostree_runs("/nonexistent/ostree", Duration::from_secs(10))
            .expect_err("no such program");

        assert!(why.contains("cannot be run"), "{why}");
    }

    #[test]
    fn an_ostree_that_hangs_is_given_up_on_and_the_limit_is_the_reason() {
        let dir = tempfile::tempdir().expect("dir");
        let fake = dir.path().join("ostree");
        emukeep_testkit::write_executable(&fake, "#!/bin/sh\nexec sleep 5\n");

        let why = ostree_runs(fake.to_str().expect("utf-8"), Duration::from_millis(100))
            .expect_err("a timeout");

        assert!(why.contains("did not answer within 100ms"), "{why}");
    }

    #[test]
    fn a_flatpak_version_line_is_read_as_numbers() {
        assert_eq!(parse_flatpak("Flatpak 1.14.10\n"), Some(vec![1, 14, 10]));
        assert_eq!(parse_flatpak("nothing"), None);
    }
}
