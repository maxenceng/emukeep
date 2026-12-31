//! Running an outside program to the end: with its output kept, a time limit and a way out when the
//! run is interrupted. `7z` extracts archives with it, `nsz` decompresses Switch files, PS3Dec
//! decrypts disc images, `ps4-pkg-tool` extracts PS4 packages, and RPCS3 installs packages and says
//! its version.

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
    command: Command,
    name: &str,
    wait: Duration,
    interrupted: &dyn Fn() -> bool,
) -> Ran {
    match ran(command, name, wait, interrupted) {
        Ended::Exited { status, out, err } => {
            if status.success() {
                return Ran::Done;
            }
            let said = last_line(&err).or_else(|| last_line(&out));
            Ran::Failed(said.unwrap_or_else(|| match status.code() {
                Some(code) => format!("{name} exited with {code}"),
                None => format!("{name} was ended by a signal"),
            }))
        }
        Ended::Stopped(ran) => ran,
    }
}

/// What a program wrote, whatever it exited with.
#[derive(Debug)]
pub(crate) struct Printed {
    /// The last 64 KiB of its output.
    pub(crate) out: String,
    /// Its last line of complaint, when it wrote any.
    pub(crate) complaint: Option<String>,
    /// How it exited: `None` when a signal ended it.
    pub(crate) code: Option<i32>,
    /// The last line with something on it, of its complaint else of its output.
    pub(crate) last: Option<String>,
}

/// Runs `command` as [`run`] does, and gives what it wrote, whatever it exited with: for a program
/// whose exit says nothing (RPCS3 aborts as it closes).
pub(crate) fn output(
    command: Command,
    name: &str,
    wait: Duration,
    interrupted: &dyn Fn() -> bool,
) -> Result<Printed, Ran> {
    match ran(command, name, wait, interrupted) {
        Ended::Exited {
            status, out, err, ..
        } => match tail(&out, 64 * 1024) {
            Some(text) => {
                let complaint = last_line(&err);
                Ok(Printed {
                    last: complaint.clone().or_else(|| last_line(&out)),
                    out: text,
                    complaint,
                    code: status.code(),
                })
            }
            None => Err(Ran::Failed(format!("{name}'s output cannot be kept"))),
        },
        Ended::Stopped(ran) => Err(ran),
    }
}

/// How a program's run ended.
enum Ended {
    /// It exited by itself; what it wrote is kept in `out` and `err`.
    Exited {
        status: std::process::ExitStatus,
        out: File,
        err: File,
    },
    /// It could not be run, or it was stopped: interrupted, or out of time.
    Stopped(Ran),
}

fn ran(mut command: Command, name: &str, wait: Duration, interrupted: &dyn Fn() -> bool) -> Ended {
    let kept = format!("{name}'s output cannot be kept");
    let (Ok(out), Ok(err)) = (tempfile::tempfile(), tempfile::tempfile()) else {
        return Ended::Stopped(Ran::Failed(kept));
    };
    let (Ok(out_for_child), Ok(err_for_child)) = (out.try_clone(), err.try_clone()) else {
        return Ended::Stopped(Ran::Failed(kept));
    };
    command
        .stdin(Stdio::null())
        .stdout(out_for_child)
        .stderr(err_for_child)
        .process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(why) => return Ended::Stopped(Ran::Failed(format!("{name} cannot be run: {why}"))),
    };
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(why) => {
                stop(&mut child);
                return Ended::Stopped(Ran::Failed(format!("{name} cannot be waited for: {why}")));
            }
        }
        if interrupted() {
            stop(&mut child);
            return Ended::Stopped(Ran::Interrupted);
        }
        if began.elapsed() >= wait {
            stop(&mut child);
            return Ended::Stopped(Ran::Failed(format!(
                "{name} did not finish in {} and was stopped",
                spoken(wait)
            )));
        }
        std::thread::sleep(POLL);
    };
    Ended::Exited { status, out, err }
}

/// `wait` as a person says it: `2 hours`, `1 hour`, `20 seconds`, else in minutes.
fn spoken(wait: Duration) -> String {
    let seconds = wait.as_secs();
    match seconds {
        s if s >= 3600 && s % 3600 == 0 => {
            let hours = s / 3600;
            format!("{hours} hour{}", if hours == 1 { "" } else { "s" })
        }
        1 => "1 second".to_owned(),
        s if s < 60 => format!("{s} seconds"),
        s => format!("{} minutes", s.div_ceil(60)),
    }
}

/// Ends `child` and everything it started, and reaps it.
fn stop(child: &mut std::process::Child) {
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        // Already gone is as good as stopped.
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.kill();
    #[expect(
        clippy::disallowed_methods,
        reason = "the child and its group were just sent SIGKILL, so this only reaps it"
    )]
    let _ = child.wait();
}

/// The last `limit` bytes written to `file`, as text.
fn tail(file: &File, limit: u64) -> Option<String> {
    let mut file = file;
    let size = file.seek(SeekFrom::End(0)).ok()?;
    file.seek(SeekFrom::Start(size.saturating_sub(limit)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The last line with something on it, of the end of what was written to `file`.
fn last_line(file: &File) -> Option<String> {
    tail(file, 16 * 1024)?
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(str::to_owned)
}
