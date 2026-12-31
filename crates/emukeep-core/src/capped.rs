//! Running a helper command that must answer: one that hangs is killed, so nothing waits on it
//! for good.

use std::io::{self, Read};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(10);
/// The least given to the readers once the command has ended, so one that ended just inside the
/// limit still has its output read.
const DRAIN_GRACE: Duration = Duration::from_millis(100);

/// What `command` printed and how it ended, or an [`io::ErrorKind::TimedOut`] once `limit` is over,
/// which also holds for a program it started that keeps its output open after it ended.
pub(crate) fn output(command: &mut Command, limit: Duration) -> io::Result<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Read while it runs: one that fills a pipe would otherwise never end.
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let began = Instant::now();
    let status = loop {
        let err = match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if began.elapsed() < limit => {
                thread::sleep(POLL);
                continue;
            }
            Ok(None) => io::Error::new(
                io::ErrorKind::TimedOut,
                format!("it did not answer within {limit:?}"),
            ),
            Err(err) => err,
        };
        let _ = child.kill();
        #[expect(
            clippy::disallowed_methods,
            reason = "the child was just sent SIGKILL, so this only reaps it"
        )]
        let _ = child.wait();
        return Err(err);
    };
    let left = || limit.saturating_sub(began.elapsed()).max(DRAIN_GRACE);
    let read = |reader: Option<Receiver<Vec<u8>>>| match reader {
        Some(reader) => reader.recv_timeout(left()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!("it ended, but its output was still held open after {limit:?}"),
            )
        }),
        None => Ok(Vec::new()),
    };
    Ok(Output {
        status,
        stdout: read(stdout)?,
        stderr: read(stderr)?,
    })
}

fn drain(mut stream: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    // Never joined: it ends when the last holder of the pipe does.
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let _ = sender.send(bytes);
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_command_prints_on_both_streams_is_returned() {
        let out = output(
            Command::new("sh").args(["-c", "echo out; echo err >&2; exit 3"]),
            Duration::from_secs(10),
        )
        .expect("ran");

        assert_eq!(out.status.code(), Some(3));
        assert_eq!(out.stdout, b"out\n");
        assert_eq!(out.stderr, b"err\n");
    }

    #[test]
    fn a_command_that_hangs_is_killed_at_the_limit() {
        let began = Instant::now();

        let err = output(Command::new("sleep").arg("30"), Duration::from_millis(100))
            .expect_err("a timeout");

        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_program_it_started_that_keeps_the_output_open_is_not_waited_for() {
        let began = Instant::now();

        let err = output(
            Command::new("sh").args(["-c", "sleep 30 &"]),
            Duration::from_millis(100),
        )
        .expect_err("a timeout");

        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert!(began.elapsed() < Duration::from_secs(10));
    }
}
