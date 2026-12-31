//! The pre-launch hook: a command run before the emulator starts, with a time limit.

use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

/// How long a hook may run before it is stopped.
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(30);

/// How a hook ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookEnd {
    /// It ran to its end: its exit code, `None` when a signal ended it.
    Exited(Option<i32>),
    /// It was still running at its timeout, and was stopped with what it had started.
    TimedOut,
    /// It could not be started, for this reason.
    NotStarted(String),
}

/// What runs a hook. A seam, so no test depends on a real command.
pub trait Hooks {
    /// Runs `command` (a program and its arguments) with `env` set beside what it inherits, and
    /// stops it after `timeout`.
    fn run(&self, command: &[String], env: &[(String, String)], timeout: Duration) -> HookEnd;
}

/// Runs a hook as a process of this machine, in a group of its own so a timeout stops what it
/// started too. Its input is empty and its output is dropped: a hook is for what it does.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemHooks;

/// How often a running hook is looked at.
const POLL: Duration = Duration::from_millis(10);

impl Hooks for SystemHooks {
    fn run(&self, command: &[String], env: &[(String, String)], timeout: Duration) -> HookEnd {
        let Some((program, args)) = command.split_first() else {
            return HookEnd::NotStarted("the hook names no command".to_owned());
        };
        let mut child = match Command::new(program)
            .args(args)
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
        {
            Ok(child) => child,
            Err(err) => return HookEnd::NotStarted(format!("{program}: {err}")),
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return HookEnd::Exited(status.code()),
                Ok(None) => {}
                Err(err) => return HookEnd::NotStarted(format!("{program}: {err}")),
            }
            if started.elapsed() >= timeout {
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
                return HookEnd::TimedOut;
            }
            std::thread::sleep(POLL);
        }
    }
}
