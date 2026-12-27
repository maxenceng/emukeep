//! What a probe needs from the machine, asked of it: gamescope with a headless backend, a Flatpak
//! new enough to run an app folder, and the room a candidate takes.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::capped;

/// How long `gamescope --help` may take.
const HELP_WAIT: Duration = Duration::from_secs(10);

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
    ostree_runs("ostree")
}

fn ostree_runs(program: &str) -> Result<(), String> {
    match Command::new(program).arg("--version").output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(format!("{program} --version ended with {}", output.status)),
        Err(err) => Err(format!("{program} cannot be run: {err}")),
    }
}

/// The version `flatpak --version` prints, as its numbers.
pub fn flatpak_version() -> Result<Vec<u64>, String> {
    let output = Command::new("flatpak")
        .arg("--version")
        .output()
        .map_err(|err| format!("flatpak cannot be run: {err}"))?;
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
    use super::{ostree_runs, parse_flatpak};

    #[test]
    fn an_ostree_that_cannot_be_run_is_the_reason() {
        let why = ostree_runs("/nonexistent/ostree").expect_err("no such program");

        assert!(why.contains("cannot be run"), "{why}");
    }

    #[test]
    fn a_flatpak_version_line_is_read_as_numbers() {
        assert_eq!(parse_flatpak("Flatpak 1.14.10\n"), Some(vec![1, 14, 10]));
        assert_eq!(parse_flatpak("nothing"), None);
    }
}
