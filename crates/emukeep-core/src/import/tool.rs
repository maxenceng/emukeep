//! Running an outside program to the end: with its output kept, a time limit and a way out when the
//! run is interrupted. `7z` extracts archives with it, and `nsz` decompresses Switch files.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

/// How often a running program is looked at.
const POLL: Duration = Duration::from_millis(20);

/// How a run of a program ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ran {
    /// It exited with success.
    Done,
    /// It did not work, and this is why: its last line of complaint.
    Failed(String),
    /// The run was interrupted: the program was stopped, and whatever it had written is left.
    Interrupted,
}

/// Runs `command`, which is `name` to a person. The program and the processes it starts are
/// stopped when `interrupted` says so or after `wait`.
pub(crate) fn run(
    mut command: Command,
    name: &str,
    wait: Duration,
    interrupted: &dyn Fn() -> bool,
) -> Ran {
    let kept = format!("{name}'s output cannot be kept");
    let (Ok(out), Ok(err)) = (tempfile::tempfile(), tempfile::tempfile()) else {
        return Ran::Failed(kept);
    };
    let (Ok(out_for_child), Ok(err_for_child)) = (out.try_clone(), err.try_clone()) else {
        return Ran::Failed(kept);
    };
    command
        .stdin(Stdio::null())
        .stdout(out_for_child)
        .stderr(err_for_child)
        .process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(why) => return Ran::Failed(format!("{name} cannot be run: {why}")),
    };
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(why) => {
                stop(&mut child);
                return Ran::Failed(format!("{name} cannot be waited for: {why}"));
            }
        }
        if interrupted() {
            stop(&mut child);
            return Ran::Interrupted;
        }
        if began.elapsed() >= wait {
            stop(&mut child);
            return Ran::Failed(format!(
                "{name} did not finish in {} minutes and was stopped",
                wait.as_secs().div_ceil(60)
            ));
        }
        std::thread::sleep(POLL);
    };
    if status.success() {
        return Ran::Done;
    }
    let said = last_line(&err).or_else(|| last_line(&out));
    Ran::Failed(said.unwrap_or_else(|| match status.code() {
        Some(code) => format!("{name} exited with {code}"),
        None => format!("{name} was ended by a signal"),
    }))
}

/// Ends `child` and everything it started, and reaps it.
fn stop(child: &mut std::process::Child) {
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        // Already gone is as good as stopped.
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The last line with something on it, of the end of what was written to `file`.
fn last_line(file: &File) -> Option<String> {
    let mut file = file;
    let size = file.seek(SeekFrom::End(0)).ok()?;
    file.seek(SeekFrom::Start(size.saturating_sub(16 * 1024)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(str::to_owned)
}
