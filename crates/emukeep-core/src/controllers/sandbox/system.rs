//! Running a command on the host.

use std::io;
use std::process::Command;
use std::time::Duration;

use super::{Output, Runner};
use crate::capped;

/// How long a Flatpak may take to start, run emukeep and print the pads.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Runs `program` as a child process, killed when it takes longer than a minute.
#[derive(Debug, Clone)]
pub struct SystemRunner {
    timeout: Duration,
}

impl SystemRunner {
    pub fn flatpak() -> Self {
        Self::with_timeout(TIMEOUT)
    }

    /// A runner that kills the command after `timeout`.
    pub fn with_timeout(timeout: Duration) -> Self {
        Self { timeout }
    }
}

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<Output, String> {
        let output =
            capped::output(Command::new(program).args(args), self.timeout).map_err(|err| {
                if err.kind() == io::ErrorKind::TimedOut {
                    format!("it did not finish in {:?}", self.timeout)
                } else {
                    err.to_string()
                }
            })?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Ok(Output {
            success: output.status.success(),
            stdout: text(&output.stdout),
            stderr: text(&output.stderr),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn sh(script: &str) -> (String, Vec<String>) {
        ("sh".to_owned(), vec!["-c".to_owned(), script.to_owned()])
    }

    #[test]
    fn what_a_command_prints_and_how_it_ended_is_returned() {
        let (program, args) = sh("echo out; echo err >&2; exit 3");

        let output = SystemRunner::flatpak().run(&program, &args).expect("ran");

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
        let err = SystemRunner::flatpak()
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

    #[test]
    fn a_program_left_holding_the_output_is_not_waited_for() {
        let (program, args) = sh("sleep 5 &");
        let started = Instant::now();

        let err = SystemRunner::with_timeout(Duration::from_millis(100))
            .run(&program, &args)
            .expect_err("a timeout");

        assert!(err.contains("did not finish"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
