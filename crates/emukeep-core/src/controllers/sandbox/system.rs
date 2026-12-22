//! Running a command on the host.

use std::io::Read as _;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::{Output, Runner};

/// How long a Flatpak may take to start, run emukeep and print the pads.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Runs `program` as a child process, killed when it takes longer than a minute.
#[derive(Debug, Clone, Default)]
pub struct SystemRunner {
    timeout: Option<Duration>,
}

impl SystemRunner {
    pub fn flatpak() -> Self {
        Self {
            timeout: Some(TIMEOUT),
        }
    }

    /// A runner that kills the command after `timeout`.
    pub fn with_timeout(timeout: Duration) -> Self {
        Self {
            timeout: Some(timeout),
        }
    }
}

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<Output, String> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| err.to_string())?;
        let drain = |mut stream: Box<dyn std::io::Read + Send>| {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = stream.read_to_end(&mut bytes);
                String::from_utf8_lossy(&bytes).into_owned()
            })
        };
        let stdout = child.stdout.take().map(|s| drain(Box::new(s)));
        let stderr = child.stderr.take().map(|s| drain(Box::new(s)));
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if self.timeout.is_some_and(|limit| started.elapsed() > limit) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "it did not finish in {:?}",
                        self.timeout.unwrap_or_default()
                    ));
                }
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(err) => return Err(err.to_string()),
            }
        };
        let text = |reader: Option<thread::JoinHandle<String>>| {
            reader
                .and_then(|reader| reader.join().ok())
                .unwrap_or_default()
        };
        Ok(Output {
            success: status.success(),
            stdout: text(stdout),
            stderr: text(stderr),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> (String, Vec<String>) {
        ("sh".to_owned(), vec!["-c".to_owned(), script.to_owned()])
    }

    #[test]
    fn what_a_command_prints_and_how_it_ended_is_returned() {
        let (program, args) = sh("echo out; echo err >&2; exit 3");

        let output = SystemRunner::default().run(&program, &args).expect("ran");

        assert_eq!(
            output,
            Output {
                success: false,
                stdout: "out\n".to_owned(),
                stderr: "err\n".to_owned()
            }
        );
    }

    #[test]
    fn a_command_that_does_not_exist_is_an_error_with_why() {
        let err = SystemRunner::default()
            .run("emukeep-no-such-program", &[])
            .expect_err("not found");

        assert!(err.contains("No such file"), "{err}");
    }

    #[test]
    fn a_command_that_takes_too_long_is_killed() {
        let (program, args) = sh("sleep 30");
        let started = Instant::now();

        let err = SystemRunner::with_timeout(Duration::from_millis(100))
            .run(&program, &args)
            .expect_err("a timeout");

        assert!(err.contains("did not finish"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
