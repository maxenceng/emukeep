use std::path::PathBuf;
use std::time::Duration;

use super::ports::{Clock, Exit, Launch, Launcher, Running, Watcher};
use crate::adapters::{CloseMethod, ProbeRecipe, WriteMoment};

#[cfg(test)]
mod tests;

const POLL: Duration = Duration::from_millis(100);
pub const SETTLE: Duration = Duration::from_secs(3);
pub const AFTER_WINDOW: Duration = Duration::from_secs(2);
pub const START_WRITE_WAIT: Duration = Duration::from_secs(20);
const WINDOW_WAIT: Duration = Duration::from_secs(20);
const EXIT_GRACE: Duration = Duration::from_secs(15);

pub struct Ports<'a> {
    pub launcher: &'a dyn Launcher,
    pub watcher: &'a dyn Watcher,
    pub clock: &'a dyn Clock,
    pub interrupted: &'a dyn Fn() -> bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ran {
    pub wrote: bool,
    pub exit: Exit,
}

#[derive(Debug, Clone, Copy)]
pub struct Wording {
    pub run: &'static str,
    pub build: &'static str,
}

const PROBE: Wording = Wording {
    run: "the probe",
    build: "the build",
};

pub fn execute(
    launch: &Launch,
    recipe: &ProbeRecipe,
    watched: &[PathBuf],
    ports: &Ports<'_>,
    timeout: Duration,
) -> Result<Ran, String> {
    execute_as(&PROBE, launch, recipe, watched, ports, timeout)
}

pub fn execute_as(
    wording: &Wording,
    launch: &Launch,
    recipe: &ProbeRecipe,
    watched: &[PathBuf],
    ports: &Ports<'_>,
    timeout: Duration,
) -> Result<Ran, String> {
    let mut watch = ports.watcher.watch(watched)?;
    let mut build = ports.launcher.launch(launch)?;
    let build = build.as_mut();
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
    started: Duration,
    timeout: Duration,
    interrupted: &'a dyn Fn() -> bool,
    wording: Wording,
}

impl Run<'_> {
    fn since_start(&self) -> Duration {
        self.clock.elapsed().saturating_sub(self.started)
    }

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

    fn pause(&self, build: &mut dyn Running, time: Duration) -> Result<(), String> {
        let end = self.clock.elapsed() + time;
        while build.exit().is_none() && self.clock.elapsed() < end {
            self.check(build)?;
            self.clock.sleep(POLL);
        }
        Ok(())
    }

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
