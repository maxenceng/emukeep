//! `apply`'s first run, made with `update`'s runner: the install's own start command on the user's
//! real home, in a nested headless display where the recipe needs a window, closed as the recipe
//! says. `apply` declares what it needs and names no `update` type, so the two meet here.

mod failed;
mod launch;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use emukeep_core::adapters::{ProcessList, StartCommand, StartMode, SystemProcesses};
use emukeep_core::apply::{self, FIRST_RUN_CAP, Start};
use emukeep_core::update::{
    self, Clock, Passing, Ports, SystemClock, SystemLauncher, SystemWatcher, Watch, Watcher,
    Wording,
};

use crate::paths::state_root;
use failed::Failed;

const WORDING: Wording = Wording {
    run: "the first run",
    build: "the emulator",
};

/// How long a closed Flatpak may stay listed as running.
const GONE_WAIT: Duration = Duration::from_secs(5);
const GONE_POLL: Duration = Duration::from_millis(100);

/// The first runs of one command.
pub struct Runner<'a> {
    home: PathBuf,
    /// Whether the command was asked to stop, when it catches signals itself (`update`).
    caught: Option<&'a dyn Fn() -> bool>,
    came: Cell<bool>,
    /// The signals caught while a first run goes, for a command that does not catch its own.
    passing: RefCell<Option<Passing>>,
    /// Whether a first run is going.
    going: Cell<bool>,
    failed: Failed,
    /// Whether a target whose last first run failed is started again.
    retries: bool,
}

impl<'a> Runner<'a> {
    /// For a command that lets a signal end it: signals are caught only while a first run goes.
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
            caught: None,
            came: Cell::new(false),
            passing: RefCell::new(None),
            going: Cell::new(false),
            failed: Failed::at(&state_root(home)),
            retries: true,
        }
    }

    /// For `launch`, which does not try a first run that failed again: it would wait for the same
    /// failure before every game.
    pub fn once(home: &Path) -> Self {
        Self {
            retries: false,
            ..Self::new(home)
        }
    }

    /// For a command that catches signals for as long as it runs, and says by `caught` whether
    /// one came.
    pub fn catching(home: &Path, caught: &'a dyn Fn() -> bool) -> Self {
        Self {
            caught: Some(caught),
            ..Self::new(home)
        }
    }
}

impl Runner<'_> {
    /// Forgets a failed first run of `target`, once it has a config however it got it. One that
    /// cannot be removed only matters if that config goes again, so nothing is said.
    pub fn forget(&self, target: &str) {
        let _ = self.failed.forget(target);
    }

    /// Whether a stop was asked for that this command has seen.
    fn asked_to_stop(&self) -> bool {
        self.passing.borrow().as_ref().is_some_and(Passing::came)
            || self.caught.is_some_and(|caught| caught())
    }
}

impl apply::FirstRun for Runner<'_> {
    fn guarded(&self, run: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        if self.caught.is_none() {
            *self.passing.borrow_mut() = Some(Passing::catch()?);
        }
        self.going.set(true);
        let result = run();
        self.going.set(false);
        if self.asked_to_stop() {
            self.came.set(true);
        }
        *self.passing.borrow_mut() = None;
        result
    }

    fn start(&self, start: &Start<'_>) -> Result<(), String> {
        if !self.retries
            && let Some(why) = self.failed.why(start.target)
        {
            return Err(format!(
                "its last first run failed ({why}) and launch does not try again, `emukeep apply {}` does",
                start.target
            ));
        }
        // Answered at once, so it is asked each time and never remembered.
        if start.recipe.start == StartMode::NestedDisplay {
            update::gamescope_headless()?;
        }
        let result = self.start_once(start);
        match &result {
            Ok(()) => self.forget(start.target),
            Err(_) if self.asked_to_stop() => {}
            Err(why) => {
                if let Err(err) = self.failed.remember(start.target, why) {
                    return Err(format!("{why}; this could not be remembered: {err}"));
                }
            }
        }
        result
    }

    fn interrupted(&self) -> bool {
        // A stop the command caught before any first run is the command's to act on.
        self.came.get() || (self.going.get() && self.asked_to_stop())
    }
}

impl Runner<'_> {
    fn start_once(&self, start: &Start<'_>) -> Result<(), String> {
        let interrupted = || self.asked_to_stop();
        let launcher = SystemLauncher::new().naming(WORDING.build);
        let clock = SystemClock::new();
        let ports = Ports {
            launcher: &launcher,
            watcher: &SystemWatcher,
            clock: &clock,
            interrupted: &interrupted,
        };
        make(start, &self.home, &ports, FIRST_RUN_CAP)?;
        match start.command {
            StartCommand::Flatpak { app_id, .. } => {
                gone(app_id, &SystemProcesses::new(), &clock, &interrupted)
            }
            StartCommand::Program { .. } => Ok(()),
        }
    }
}

/// Waits until Flatpak no longer lists `app`: it does for most of a second after the app has ended,
/// and the steps after this one would take the target for running.
fn gone(
    app: &str,
    processes: &dyn ProcessList,
    clock: &dyn Clock,
    interrupted: &dyn Fn() -> bool,
) -> Result<(), String> {
    let end = clock.elapsed() + GONE_WAIT;
    loop {
        // A list that cannot be read says nothing either way, and the program has ended.
        let listed = processes
            .flatpak_apps()
            .is_ok_and(|apps| apps.iter().any(|listed| listed == app));
        if !listed || interrupted() {
            return Ok(());
        }
        if clock.elapsed() >= end {
            return Err(format!(
                "the emulator was still running {} s after it was closed",
                GONE_WAIT.as_secs()
            ));
        }
        clock.sleep(GONE_POLL);
    }
}

/// Starts it and closes it, and says why when it did not write.
fn make(start: &Start<'_>, home: &Path, ports: &Ports<'_>, cap: Duration) -> Result<(), String> {
    let launch = launch::of(start.command, start.recipe, home);
    let watcher = EveryFile(ports.watcher);
    let ports = Ports {
        launcher: ports.launcher,
        watcher: &watcher,
        clock: ports.clock,
        interrupted: ports.interrupted,
    };
    let ran = update::execute_as(&WORDING, &launch, start.recipe, start.written, &ports, cap)?;
    if ran.wrote {
        Ok(())
    } else {
        Err("the emulator was closed without writing its config".to_owned())
    }
}

/// A watch that reports a write once every file has had one, not the first of them: a generic
/// target is done when all the files the intent writes are there.
struct EveryFile<'a>(&'a dyn Watcher);

impl Watcher for EveryFile<'_> {
    fn watch(&self, files: &[PathBuf]) -> Result<Box<dyn Watch>, String> {
        let waiting = files
            .iter()
            .map(|file| self.0.watch(std::slice::from_ref(file)))
            .collect::<Result<_, _>>()?;
        Ok(Box::new(Waiting(waiting)))
    }
}

/// The watches of the files not written yet.
struct Waiting(Vec<Box<dyn Watch>>);

impl Watch for Waiting {
    fn written(&mut self, within: Duration) -> bool {
        if self.0.is_empty() {
            return false;
        }
        // Only the first is waited for; the others are only asked what they saw.
        let mut wait = within;
        self.0
            .retain_mut(|watch| !watch.written(std::mem::take(&mut wait)));
        self.0.is_empty()
    }
}
