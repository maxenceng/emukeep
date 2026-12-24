//! `emukeep update` and `emukeep rollback`: the `update` context decides the order of the steps and
//! what a failure does; this crate is where the contexts it may not read meet it. The adapters say
//! which install is followed and whether it runs, the doctor's checks admit each emulator, the
//! candidate is fetched and probed as `check-update` does it, and `apply` writes the intent once
//! the build is promoted.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use emukeep_core::adapters::{
    Adapter, AdapterRegistry, EsDeAdapter, Host, RunState, SystemProcesses,
};
use emukeep_core::apply::{self, Request as ApplyRequest};
use emukeep_core::doctor::{self, Feature, Gate, Targets};
use emukeep_core::intent::Intent;
use emukeep_core::update::{
    self, Age, Candidate, Followed, Interrupt, Obtained, Report, Schedule, Store, SystemFlatpak,
    SystemNotifier, UpdateMachine, UpdateRequest, UpdateSteps,
};

use crate::{automap, display, gate, layouts, sdl, update as check};

/// What `update` was asked.
pub struct Args<'a> {
    pub emulators: &'a [String],
    pub accept_inconclusive: bool,
    pub allow_downgrade: bool,
    pub install_timer: bool,
    pub scheduled: bool,
    pub timeout: Duration,
}

/// `$XDG_STATE_HOME/emukeep`, else `~/.local/state/emukeep`.
fn state_root(home: &Path) -> PathBuf {
    xdg("XDG_STATE_HOME", home, ".local/state").join("emukeep")
}

/// `$XDG_CONFIG_HOME/systemd/user`, else `~/.config/systemd/user`.
fn user_units(home: &Path) -> PathBuf {
    xdg("XDG_CONFIG_HOME", home, ".config").join("systemd/user")
}

fn xdg(name: &str, home: &Path, fallback: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(fallback))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Runs `update`. `examine` runs the doctor's checks, which ask the network: a scheduled run that
/// is not due, and the timer's install, run none.
pub fn run(
    host: &Host,
    registry: &AdapterRegistry,
    examine: impl FnOnce() -> doctor::Report,
    args: &Args<'_>,
) -> ExitCode {
    let store = Store::at(&state_root(&host.home));
    if args.install_timer {
        return install_timer(&host.home);
    }
    let now = now();
    let schedule = Schedule::of(&store);
    if args.scheduled && !schedule.due(now) {
        let days = schedule
            .last_good()
            .map_or(0, |last| now.saturating_sub(last) / 86_400);
        let plural = if days == 1 { "" } else { "s" };
        println!(
            "the last good update was {days} day{plural} ago: a scheduled run updates once it is {} days old",
            update::SCHEDULE_DAYS
        );
        return ExitCode::SUCCESS;
    }
    let report = examine();
    let interrupt = match Interrupt::catch() {
        Ok(interrupt) => interrupt,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let interrupted = || interrupt.came();
    let ran = gate::gated(
        &report,
        Feature::Update,
        Targets::Each,
        &mut std::io::stderr(),
        |intent| {
            let processes = SystemProcesses::new();
            let flathub = SystemFlatpak::new(&interrupted);
            // A deploy is not stopped by Ctrl-C: once it ends, the run puts the previous commit
            // back, which a deploy killed halfway could not promise.
            let never = || false;
            let deployer = SystemFlatpak::new(&never);
            let steps = CliSteps {
                intent,
                report: &report,
                registry,
                host,
                processes: &processes,
                flathub: &flathub,
                interrupted: &interrupted,
                timeout: args.timeout,
            };
            update::update_all(
                &UpdateRequest {
                    emulators: args.emulators,
                    accept_inconclusive: args.accept_inconclusive,
                    allow_downgrade: args.allow_downgrade,
                    now,
                },
                &UpdateMachine {
                    steps: &steps,
                    store: &store,
                    flatpak: &deployer,
                    notify: &SystemNotifier::new(),
                    interrupted: &interrupted,
                },
            )
        },
    );
    let Some(done) = ran else {
        return ExitCode::FAILURE;
    };
    if done.good()
        && let Err(why) = schedule.record_good(now)
    {
        eprintln!("the good run could not be recorded for the schedule: {why}");
    }
    let _ = std::io::stdout().write_all(done.text().as_bytes());
    ExitCode::from(done.exit_code())
}

/// Runs `rollback` of `emulator`.
pub fn rollback(
    host: &Host,
    registry: &AdapterRegistry,
    report: &doctor::Report,
    emulator: &str,
) -> ExitCode {
    let store = Store::at(&state_root(&host.home));
    let never = || false;
    let ran = gate::gated(
        report,
        Feature::Update,
        Targets::Each,
        &mut std::io::stderr(),
        |intent| {
            let processes = SystemProcesses::new();
            let flathub = SystemFlatpak::new(&never);
            let steps = CliSteps {
                intent,
                report,
                registry,
                host,
                processes: &processes,
                flathub: &flathub,
                interrupted: &never,
                timeout: Duration::from_secs(check::DEFAULT_TIMEOUT),
            };
            update::rollback(
                emulator,
                &UpdateMachine {
                    steps: &steps,
                    store: &store,
                    flatpak: &flathub,
                    notify: &SystemNotifier::new(),
                    interrupted: &never,
                },
            )
        },
    );
    match ran {
        Some(Ok(done)) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Some(Err(why)) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
        None => ExitCode::FAILURE,
    }
}

fn install_timer(home: &Path) -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => {
            eprintln!("the path of emukeep cannot be read: {err}");
            return ExitCode::FAILURE;
        }
    };
    let systemctl = |args: &[&str]| match Command::new("systemctl").args(args).output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(format!(
            "systemctl {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(err) => Err(format!("systemctl cannot be run: {err}")),
    };
    match update::install_timer(&user_units(home), &exe, &systemctl) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// The steps of a run, answered on this machine.
struct CliSteps<'a> {
    intent: &'a Intent,
    report: &'a doctor::Report,
    registry: &'a AdapterRegistry,
    host: &'a Host,
    processes: &'a SystemProcesses,
    flathub: &'a SystemFlatpak<'a>,
    interrupted: &'a dyn Fn() -> bool,
    timeout: Duration,
}

impl CliSteps<'_> {
    fn adapter(&self, emulator: &str) -> Option<Box<dyn Adapter>> {
        let target = self.intent.targets().get(emulator)?;
        self.registry.adapter(emulator, target)
    }

    /// Runs `with` on the display profile and the layouts an apply on this machine uses, so the
    /// plan backed up and the apply run see the same intent.
    fn with_apply_inputs<T>(
        &self,
        with: impl FnOnce(&dyn apply::Layouts, Option<&emukeep_core::display::Matched>) -> T,
    ) -> Result<T, String> {
        let env = |name: &str| std::env::var_os(name);
        let forced = display::forced(None, &env);
        let detection = display::detection(self.host.is_steam_deck());
        let matched = display::matched(self.intent, &detection, &forced)?;
        let automap = automap::view(&self.registry.emudeck());
        Ok(sdl::on_this_machine(self.host, |resolver| {
            let composed = layouts::Composed {
                host: self.host,
                resolver,
                automap: &automap,
                docked: matched
                    .as_ref()
                    .is_some_and(|matched| matched.docked().unwrap_or(false)),
            };
            with(&composed, matched.as_ref())
        }))
    }
}

impl UpdateSteps for CliSteps<'_> {
    fn every_target(&self) -> Vec<String> {
        self.intent.targets().keys().cloned().collect()
    }

    fn frontend_running(&self) -> Option<String> {
        match EsDeAdapter::new("esde", self.host.clone()).is_running(self.processes) {
            RunState::Running => Some(
                "ES-DE is running: close it, and the emulators it started, before updating"
                    .to_owned(),
            ),
            RunState::CannotList => Some(
                "whether ES-DE runs cannot be told: the running processes cannot be listed"
                    .to_owned(),
            ),
            RunState::NotRunning | RunState::Undeclared => None,
        }
    }

    fn running(&self, emulator: &str) -> Option<String> {
        let adapter = self.adapter(emulator)?;
        match adapter.is_running(self.processes) {
            RunState::Running => Some(format!(
                "{emulator} is running, and would write its old settings back when it closes"
            )),
            RunState::CannotList => Some(format!(
                "whether {emulator} runs cannot be told: the running processes cannot be listed"
            )),
            RunState::NotRunning | RunState::Undeclared => None,
        }
    }

    fn followed(&self, emulator: &str) -> Result<Followed, String> {
        let mut followed =
            update::followed(self.intent, emulator, self.adapter(emulator).as_deref())?;
        // What apply would write besides the logical and per-game files: content files and
        // folders. A target that cannot be staged is no update: apply would refuse it after the
        // promotion.
        let writes = self
            .with_apply_inputs(|layouts, matched| {
                apply::writes(self.intent, self.registry, layouts, matched, emulator)
            })
            .and_then(|writes| writes)
            .map_err(|why| {
                format!("what apply would write for {emulator} cannot be told: {why}")
            })?;
        let mut files: std::collections::BTreeSet<_> = followed.files.into_iter().collect();
        files.extend(writes.files);
        followed.files = files.into_iter().collect();
        followed.folders = writes.folders;
        Ok(followed)
    }

    fn admitted(&self, emulator: &str) -> Result<(), String> {
        match self.report.gate(Feature::Update, Targets::One(emulator)) {
            Gate::Go { .. } => Ok(()),
            Gate::Stop { missing } => Err(missing
                .iter()
                .map(|check| doctor::check_text(check).trim_end().replace('\n', "; "))
                .collect::<Vec<_>>()
                .join("; ")),
        }
    }

    fn obtain(&self, emulator: &str) -> Result<Obtained, Box<Report>> {
        let Some(adapter) = self.adapter(emulator) else {
            return Err(Box::new(Report::refused(
                emulator,
                format!("emukeep has no adapter for {emulator}"),
            )));
        };
        check::followed_candidate(
            self.intent,
            adapter.as_ref(),
            emulator,
            self.flathub,
            self.interrupted,
        )
    }

    fn candidate_version(&self, emulator: &str, candidate: &Candidate) -> Age {
        let Some(adapter) = self.adapter(emulator) else {
            return Age::Newer(None);
        };
        let installed = adapter.launched().and_then(|install| install.version);
        update::age(adapter.as_ref(), installed.as_ref(), candidate)
    }

    fn probe(&self, emulator: &str, candidate: &Candidate) -> Report {
        let Some(adapter) = self.adapter(emulator) else {
            return Report::refused(emulator, format!("emukeep has no adapter for {emulator}"));
        };
        check::probe_build(
            self.intent,
            adapter.as_ref(),
            &check::Probe {
                name: emulator,
                home: &self.host.home,
                candidate,
                timeout: self.timeout,
                install_runtimes: true,
                flathub: self.flathub,
                interrupted: self.interrupted,
            },
        )
    }

    fn apply(&self, emulator: &str) -> Result<Vec<String>, String> {
        let gate = |target: &str| self.report.admission(target);
        let targets = [emulator.to_owned()];
        let result = self.with_apply_inputs(|layouts, matched| {
            apply::run(
                self.intent,
                &apply::Machine {
                    adapters: self.registry,
                    processes: self.processes,
                    gate: &gate,
                    layouts,
                },
                &ApplyRequest {
                    targets: &targets,
                    dry_run: false,
                    force: false,
                    display: matched,
                },
            )
        })?;
        let lines: Vec<String> = apply::text(&result).lines().map(str::to_owned).collect();
        if result.succeeded() {
            Ok(lines)
        } else {
            Err(lines.join("; "))
        }
    }
}
