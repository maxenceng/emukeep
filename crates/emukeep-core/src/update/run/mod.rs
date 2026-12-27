//! Running a probed build: start it, wait for what its recipe says it writes, close it as its
//! recipe says, and say whether it wrote. Every wait is capped by the probe's timeout, after which
//! the build is killed and the probe says so.

use std::path::PathBuf;
use std::time::Duration;

use super::ports::{Clock, Exit, Launch, Launcher, Running, Watcher};
use crate::adapters::{CloseMethod, ProbeRecipe, WriteMoment};

#[cfg(test)]
mod tests;

/// How often a wait looks again.
const POLL: Duration = Duration::from_millis(100);
/// How long a build with no window is left to load its config before it is closed.
pub const SETTLE: Duration = Duration::from_secs(3);
/// How long a window is left, once up, before it is closed: to load its config, and to be ready
/// for a close request at all.
pub const AFTER_WINDOW: Duration = Duration::from_secs(2);
/// How long a build that may write at its start is watched for the write before it is closed.
pub const START_WRITE_WAIT: Duration = Duration::from_secs(20);
/// How long a window is waited for once the config is written, or the watch for it has ended, before
/// the build is asked to close as a process.
const WINDOW_WAIT: Duration = Duration::from_secs(20);
/// How long a closed build is given to save and end, at each step of the ladder.
const EXIT_GRACE: Duration = Duration::from_secs(15);

/// The seams a run uses.
pub struct Ports<'a> {
    pub launcher: &'a dyn Launcher,
    pub watcher: &'a dyn Watcher,
    pub clock: &'a dyn Clock,
    /// Whether the user asked emukeep to stop (SIGINT, SIGTERM): the build is then killed and the
    /// probe ends as any failed one does, its scratch removed and the user's files put back.
    pub interrupted: &'a dyn Fn() -> bool,
}

/// A build that ended and may have written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ran {
    /// Whether a watched file was written while it ran.
    pub wrote: bool,
    pub exit: Exit,
}

/// What a run calls itself and what it started, in the reasons it gives.
#[derive(Debug, Clone, Copy)]
pub struct Wording {
    pub run: &'static str,
    pub build: &'static str,
}

const PROBE: Wording = Wording {
    run: "the probe",
    build: "the build",
};

/// Starts the build and closes it, as `recipe` says. The reason the probe cannot tell, when the
/// build ended before it wrote, did not close, or outlived `timeout`.
pub fn execute(
    launch: &Launch,
    recipe: &ProbeRecipe,
    watched: &[PathBuf],
    ports: &Ports<'_>,
    timeout: Duration,
) -> Result<Ran, String> {
    execute_as(&PROBE, launch, recipe, watched, ports, timeout)
}

/// [`execute`] for a run that is not a probe, which says so in its reasons.
pub fn execute_as(
    wording: &Wording,
    launch: &Launch,
    recipe: &ProbeRecipe,
    watched: &[PathBuf],
    ports: &Ports<'_>,
    timeout: Duration,
) -> Result<Ran, String> {
    // The watch comes first, so a write at the very start is not missed.
    let mut watch = ports.watcher.watch(watched)?;
    let mut build = ports.launcher.launch(launch)?;
    let build = build.as_mut();
    // Every wait counts from the build's start, not from the probe's: copying the config, asking
    // a sandbox and starting the display take no time from the build.
    let run = Run {
        clock: ports.clock,
        started: ports.clock.elapsed(),
        timeout,
        interrupted: ports.interrupted,
        wording: *wording,
    };
    let mut wrote = false;
    let nested = launch.display == super::ports::Display::Nested;
    let early = |wrote: bool, exit: Exit| -> Result<Ran, String> {
        if wrote {
            Ok(Ran { wrote, exit })
        } else {
            Err(format!(
                "{} exited ({}) before its config was written",
                wording.build,
                match exit.code {
                    Some(code) => format!("code {code}"),
                    None => "ended by a signal".to_owned(),
                }
            ))
        }
    };
    match recipe.writes {
        WriteMoment::AtStart | WriteMoment::MaybeAtStart => {
            let limit = (recipe.writes == WriteMoment::MaybeAtStart).then_some(START_WRITE_WAIT);
            loop {
                if let Some(exit) = build.exit() {
                    wrote |= watch.written(Duration::ZERO);
                    return early(wrote, exit);
                }
                run.check(build)?;
                if watch.written(POLL) {
                    wrote = true;
                    break;
                }
                if limit.is_some_and(|limit| run.since_start() >= limit) {
                    break;
                }
            }
            if recipe.close == CloseMethod::WmDeleteWindow {
                run.wait_for(build, WINDOW_WAIT, |build| build.window_up())?;
                // A close request sent the moment the window maps can be lost: Azahar's is, after
                // which it hides the window, keeps running and ignores SIGTERM.
                if build.window_up() {
                    run.pause(build, AFTER_WINDOW)?;
                }
            }
        }
        WriteMoment::OnClose => {
            if nested {
                run.until(build, |build| build.window_up())?;
                run.pause(build, AFTER_WINDOW)?;
            } else {
                run.pause(build, SETTLE)?;
            }
            if let Some(exit) = build.exit() {
                wrote |= watch.written(Duration::ZERO);
                return early(wrote, exit);
            }
        }
    }
    let exit = run.close(build, recipe.close)?;
    wrote |= watch.written(Duration::ZERO);
    Ok(Ran { wrote, exit })
}

struct Run<'a> {
    clock: &'a dyn Clock,
    /// When the build was started, by the clock.
    started: Duration,
    timeout: Duration,
    interrupted: &'a dyn Fn() -> bool,
    wording: Wording,
}

impl Run<'_> {
    fn since_start(&self) -> Duration {
        self.clock.elapsed().saturating_sub(self.started)
    }

    /// Kills the build when the probe is out of time, or was interrupted.
    fn check(&self, build: &mut dyn Running) -> Result<(), String> {
        if (self.interrupted)() {
            build.kill();
            let Wording { run, build } = self.wording;
            return Err(format!("{run} was interrupted and {build} was killed"));
        }
        if self.since_start() >= self.timeout {
            build.kill();
            return Err(format!(
                "{} timed out after {} s and {} was killed",
                self.wording.run,
                self.timeout.as_secs(),
                self.wording.build
            ));
        }
        Ok(())
    }

    /// Waits until `ready`, while the build runs. A build that ends first is no longer to be
    /// closed: the caller reads what it did.
    fn until(
        &self,
        build: &mut dyn Running,
        ready: impl Fn(&mut dyn Running) -> bool,
    ) -> Result<(), String> {
        while build.exit().is_none() && !ready(build) {
            self.check(build)?;
            self.clock.sleep(POLL);
        }
        Ok(())
    }

    /// [`until`](Self::until), for at most `within`.
    fn wait_for(
        &self,
        build: &mut dyn Running,
        within: Duration,
        ready: impl Fn(&mut dyn Running) -> bool,
    ) -> Result<(), String> {
        let end = self.clock.elapsed() + within;
        while build.exit().is_none() && !ready(build) && self.clock.elapsed() < end {
            self.check(build)?;
            self.clock.sleep(POLL);
        }
        Ok(())
    }

    /// Lets `time` pass while the build runs.
    fn pause(&self, build: &mut dyn Running, time: Duration) -> Result<(), String> {
        let end = self.clock.elapsed() + time;
        while build.exit().is_none() && self.clock.elapsed() < end {
            self.check(build)?;
            self.clock.sleep(POLL);
        }
        Ok(())
    }

    /// Closes the build as the recipe says: the window's close request, then SIGTERM, then a kill.
    fn close(&self, build: &mut dyn Running, method: CloseMethod) -> Result<Exit, String> {
        if let Some(exit) = build.exit() {
            return Ok(exit);
        }
        let asked_window = method == CloseMethod::WmDeleteWindow && build.close_window();
        if !asked_window {
            build.terminate();
        }
        if let Some(exit) = self.exit_within(build, EXIT_GRACE)? {
            return Ok(exit);
        }
        if asked_window {
            build.terminate();
            if let Some(exit) = self.exit_within(build, EXIT_GRACE)? {
                return Ok(exit);
            }
        }
        build.kill();
        Err(format!(
            "{} did not close within {} s and was killed, so it did not save",
            self.wording.build,
            EXIT_GRACE.as_secs() * if asked_window { 2 } else { 1 }
        ))
    }

    fn exit_within(
        &self,
        build: &mut dyn Running,
        within: Duration,
    ) -> Result<Option<Exit>, String> {
        let end = self.clock.elapsed() + within;
        loop {
            if let Some(exit) = build.exit() {
                return Ok(Some(exit));
            }
            if self.clock.elapsed() >= end {
                return Ok(None);
            }
            self.check(build)?;
            self.clock.sleep(POLL);
        }
    }
}
