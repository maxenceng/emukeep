//! `emukeep launch`: runs the steps before an emulator starts, then starts it.
//!
//! The `launch` context decides the order and what a failing step does; this crate is where the
//! contexts it may not read meet it: the intent and the doctor's checks, `apply`, `pads`, the
//! display and the adapters each answer the step that is theirs.

mod steps;

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use emukeep_core::adapters::{AdapterRegistry, RemembersImages, RunsImage, SystemProcesses};
use emukeep_core::apply::FirstRun as _;
use emukeep_core::doctor::Report;
use emukeep_core::launch::{
    Decision, Evdev, Level, Log, ParentMachine, Request, SANDBOX_LISTING_ENDS, SystemHooks,
    SystemWindows, hand_over, log_path, prepare, supervise,
};
use emukeep_core::update::hand_back_signals;

use crate::first_run::Runner;
use crate::{display, host};

pub use steps::Machine;

/// The exit of a launch stopped before the emulator started, as a shell reports SIGINT.
const INTERRUPTED: u8 = 130;

/// What `launch` was asked on the command line.
pub struct Args<'a> {
    pub emulator: &'a str,
    /// The arguments after `--`, which the emulator is given.
    pub args: &'a [String],
    pub profile: Option<&'a str>,
}

/// The registry `launch` reads installs with: an AppImage's version is read once, not by each
/// step that lists installs, so the work before the start stays within its budget.
pub fn registry() -> AdapterRegistry {
    AdapterRegistry::on(host())
        .with_appimage_runtime(Arc::new(RemembersImages::over(Arc::new(RunsImage))))
}

/// Runs the launch: whatever `examine` found, the emulator starts unless it runs or cannot be
/// started. The exit code is the emulator's when this process stays its parent.
pub fn run(
    report: &Report,
    registry: AdapterRegistry,
    args: &Args<'_>,
    began: Instant,
) -> ExitCode {
    let host = host();
    let env = |name: &str| std::env::var_os(name);
    let mut log = Log::at(&log_path(&env, &host.home), || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    });
    let processes = SystemProcesses::new();
    let forced = display::forced(args.profile, &env);
    let detection = display::detection(host.is_steam_deck());
    let first_run = Runner::once(&host.home);
    let decision = {
        let machine = Machine::new(steps::Inputs {
            report,
            registry: &registry,
            host: &host,
            processes: &processes,
            emulator: args.emulator,
            forced: &forced,
            detection: &detection,
            first_run: &first_run,
            sandbox_deadline: began + SANDBOX_LISTING_ENDS,
        });
        prepare(
            &Request {
                emulator: args.emulator,
                args: args.args,
                home: &host.home,
                began,
            },
            &machine,
            &SystemHooks,
            &mut log,
        )
    };
    // A failed first run never blocks play, but a user who stopped one does not want the game.
    if first_run.interrupted() {
        log.note(
            Level::Failure,
            "stopped during the first run: the emulator is not started",
        );
        warn(&mut log);
        return ExitCode::from(INTERRUPTED);
    }
    // Dropped before the emulator starts: a process that hands itself over runs no destructor,
    // so what the registry unpacked would stay in the temp dir.
    drop(registry);
    match decision {
        Decision::Refused(reason) => {
            warn(&mut log);
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
        Decision::Start(launching) if launching.parent => {
            warn(&mut log);
            // From here the signals are the emulator's: `supervise` passes them on.
            hand_back_signals();
            let code = supervise(
                &launching.invocation,
                &mut ParentMachine {
                    pads: &mut Evdev::at(&display::sysfs(), &display::dev_input()),
                    windows: &SystemWindows::default(),
                    proc_root: Path::new("/proc"),
                },
                &mut log,
            );
            match code {
                Ok(code) => {
                    warn(&mut log);
                    ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1))
                }
                Err(reason) => cannot_start(&mut log, &reason),
            }
        }
        Decision::Start(launching) => {
            warn(&mut log);
            let reason = hand_over(&launching.invocation);
            cannot_start(&mut log, &reason)
        }
    }
}

fn cannot_start(log: &mut Log, reason: &str) -> ExitCode {
    log.note(
        Level::Failure,
        &format!("the emulator could not be started: {reason}"),
    );
    warn(log);
    eprintln!("the emulator could not be started: {reason}");
    ExitCode::FAILURE
}

/// Writes the log. A log that cannot be written is said once, and never stops the launch.
fn warn(log: &mut Log) {
    if let Some(problem) = log.flush() {
        eprintln!("emukeep: {problem}");
    }
}
