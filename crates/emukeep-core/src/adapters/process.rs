//! The port through which an adapter learns what is running, and the system's own adapter of it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::adapter::RunState;

/// Why `name` must not be written now, when it must not, for the command `writer` that would write
/// it: it runs, and would overwrite what is written when it exits; or whether it runs is not
/// known, as the running processes could not be listed, unless `force` vouches that it does not.
/// A target known to run is refused with `force` too.
pub fn running_refusal(name: &str, state: RunState, force: bool, writer: &str) -> Option<String> {
    match state {
        RunState::Running => Some(format!(
            "{name} is running: close it first, as it would overwrite what {writer} writes when it exits"
        )),
        RunState::CannotList if !force => Some(format!(
            "whether {name} runs is not known, as the running processes could not be listed: close it, then run again with --force"
        )),
        RunState::CannotList | RunState::NotRunning | RunState::Undeclared => None,
    }
}

/// What is running right now. A seam, so no test depends on a real process.
pub trait ProcessList {
    /// The names every running process goes by: its command name and the name its first argument
    /// gives. A process may be listed under more than one.
    fn process_names(&self) -> io::Result<Vec<String>>;

    /// The app ids of the running Flatpak apps. Empty when Flatpak is not installed.
    fn flatpak_apps(&self) -> io::Result<Vec<String>>;

    /// The executable each running process runs, which an AppImage is told by: its command name
    /// is `AppRun` and its first argument is the AppImage, called whatever the user likes. A
    /// process whose executable cannot be read (another user's) is left out. A list that cannot
    /// say, as one written before executables were asked for, is an error, so a target told by
    /// its executable is not reported idle on a guess.
    fn executables(&self) -> io::Result<Vec<PathBuf>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this process list does not give executables",
        ))
    }
}

/// The processes of this machine: `/proc` for processes and `flatpak ps` for Flatpak apps.
#[derive(Debug, Clone)]
pub struct SystemProcesses {
    proc_root: PathBuf,
}

impl SystemProcesses {
    pub fn new() -> Self {
        Self::at("/proc")
    }

    /// Reads processes from `proc_root` laid out like `/proc`, for a fixture.
    pub fn at(proc_root: impl Into<PathBuf>) -> Self {
        Self {
            proc_root: proc_root.into(),
        }
    }
}

impl Default for SystemProcesses {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessList for SystemProcesses {
    fn process_names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.proc_root)? {
            let path = entry?.path();
            if is_pid_dir(&path) {
                // A process may exit between listing and reading: it is simply not running.
                names.extend(names_of(&path));
            }
        }
        Ok(names)
    }

    fn executables(&self) -> io::Result<Vec<PathBuf>> {
        let mut executables = Vec::new();
        for entry in fs::read_dir(&self.proc_root)? {
            let path = entry?.path();
            if is_pid_dir(&path) {
                // Not readable for another user's process, and gone for one that exited.
                executables.extend(fs::read_link(path.join("exe")).ok());
            }
        }
        Ok(executables)
    }

    fn flatpak_apps(&self) -> io::Result<Vec<String>> {
        match Command::new("flatpak")
            .args(["ps", "--columns=application"])
            .output()
        {
            Ok(output) if output.status.success() => {
                Ok(parse_flatpak_ps(&String::from_utf8_lossy(&output.stdout)))
            }
            Ok(output) => Err(io::Error::other(format!(
                "flatpak ps failed: {}",
                output.status
            ))),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(err),
        }
    }
}

fn is_pid_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The names of the process whose `/proc/<pid>` dir is `dir`: `comm`, and the file name of the
/// first argument in `cmdline`.
fn names_of(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(comm) = fs::read_to_string(dir.join("comm")) {
        names.push(comm.trim_end().to_owned());
    }
    if let Ok(cmdline) = fs::read(dir.join("cmdline"))
        && let Some(first) = cmdline.split(|&b| b == 0).next()
        && let Some(name) = Path::new(&*String::from_utf8_lossy(first)).file_name()
    {
        names.push(name.to_string_lossy().into_owned());
    }
    names
}

/// The app ids `flatpak ps --columns=application` prints, one per line.
fn parse_flatpak_ps(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether a listed process name `listed` is the process called `declared`. Linux cuts a
/// command name at 15 bytes, so a longer declared name matches its first 15 bytes too.
fn names_process(listed: &str, declared: &str) -> bool {
    const COMM_LEN: usize = 15;
    listed == declared
        || (declared.len() > COMM_LEN
            && declared.as_bytes().get(..COMM_LEN) == Some(listed.as_bytes()))
}

/// Whether a target runs, by the process name it goes by and the Flatpak app id it has. Not
/// running is only said when every way given was listed and none found it.
pub(super) fn run_state(
    processes: &dyn ProcessList,
    name: Option<&str>,
    flatpak: Option<&str>,
) -> RunState {
    let mut every_listing_worked = true;
    if let Some(name) = name {
        match processes.process_names() {
            Ok(names) if names.iter().any(|n| names_process(n, name)) => return RunState::Running,
            Ok(_) => {}
            Err(_) => every_listing_worked = false,
        }
    }
    if let Some(app) = flatpak {
        match processes.flatpak_apps() {
            Ok(apps) if apps.iter().any(|a| a == app) => return RunState::Running,
            Ok(_) => {}
            Err(_) => every_listing_worked = false,
        }
    }
    if every_listing_worked {
        RunState::NotRunning
    } else {
        RunState::CannotList
    }
}

/// Whether a process runs an executable whose file is called `file_name`, wherever it is: an
/// AppImage runs `usr/bin/<name>` under its own mount.
pub(super) fn runs_executable(processes: &dyn ProcessList, file_name: &str) -> RunState {
    match processes.executables() {
        Ok(executables)
            if executables
                .iter()
                .any(|e| e.file_name() == Some(file_name.as_ref())) =>
        {
            RunState::Running
        }
        Ok(_) => RunState::NotRunning,
        Err(_) => RunState::CannotList,
    }
}

/// The state that says more: running over not known over not running.
pub(super) fn worse(a: RunState, b: RunState) -> RunState {
    let rank = |s| match s {
        RunState::Running => 2,
        RunState::CannotList => 1,
        _ => 0,
    };
    if rank(b) > rank(a) { b } else { a }
}

#[cfg(test)]
mod tests;
