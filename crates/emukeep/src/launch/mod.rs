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

const INTERRUPTED: u8 = 130;

pub struct Args<'a> {
    pub emulator: &'a str,
    pub args: &'a [String],
    pub profile: Option<&'a str>,
}

pub fn registry() -> AdapterRegistry {
    AdapterRegistry::on(host())
        .with_appimage_runtime(Arc::new(RemembersImages::over(Arc::new(RunsImage))))
}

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
    if first_run.interrupted() {
        log.note(
            Level::Failure,
            "stopped during the first run: the emulator is not started",
        );
        warn(&mut log);
        return ExitCode::from(INTERRUPTED);
    }
    drop(registry);
    match decision {
        Decision::Refused(reason) => {
            warn(&mut log);
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
        Decision::Start(launching) if launching.parent => {
            warn(&mut log);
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

fn warn(log: &mut Log) {
    if let Some(problem) = log.flush() {
        eprintln!("emukeep: {problem}");
    }
}
