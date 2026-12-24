//! Extracting an archive with the user's `7z`, into a scratch folder, with a time limit and a way
//! out when the run is interrupted.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

/// How often a running `7z` is looked at.
const POLL: Duration = Duration::from_millis(20);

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
    let (Ok(out), Ok(err)) = (tempfile::tempfile(), tempfile::tempfile()) else {
        return Extraction::Failed("7z's output cannot be kept".to_owned());
    };
    let (Ok(out_for_child), Ok(err_for_child)) = (out.try_clone(), err.try_clone()) else {
        return Extraction::Failed("7z's output cannot be kept".to_owned());
    };
    let mut command = Command::new(program);
    command
        .args(["x", "-y"])
        .arg(format!("-o{}", into.display()))
        .arg(archive)
        .stdin(Stdio::null())
        .stdout(out_for_child)
        .stderr(err_for_child)
        .process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(why) => return Extraction::Failed(format!("7z cannot be run: {why}")),
    };
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(why) => {
                stop(&mut child);
                return Extraction::Failed(format!("7z cannot be waited for: {why}"));
            }
        }
        if interrupted() {
            stop(&mut child);
            return Extraction::Interrupted;
        }
        if began.elapsed() >= wait {
            stop(&mut child);
            return Extraction::Failed(format!(
                "7z did not finish in {} minutes and was stopped",
                wait.as_secs().div_ceil(60)
            ));
        }
        std::thread::sleep(POLL);
    };
    if status.success() {
        return Extraction::Done;
    }
    let said = last_line(&err).or_else(|| last_line(&out));
    Extraction::Failed(said.unwrap_or_else(|| match status.code() {
        Some(code) => format!("7z exited with {code}"),
        None => "7z was ended by a signal".to_owned(),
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
