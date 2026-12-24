//! `emukeep merge-discs`: the `import` context merges each ES-DE set; this crate gates it on the
//! doctor's checks, hands it what runs and the interruption, and says where the backups go.

use std::io::Write as _;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use emukeep_core::adapters::{AdapterRegistry, Host, SystemProcesses};
use emukeep_core::doctor::{Feature, Report, Targets};
use emukeep_core::import::{self, Machine, Request};
use emukeep_core::update::Interrupt;

use crate::gate;
use crate::paths::state_root;

/// What `merge-discs` was asked.
pub struct Args {
    pub dry_run: bool,
    pub force: bool,
}

pub fn run(report: &Report, registry: &AdapterRegistry, host: &Host, args: &Args) -> ExitCode {
    let interrupt = match Interrupt::catch() {
        Ok(interrupt) => interrupt,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let interrupted = || interrupt.came();
    let processes = SystemProcesses::new();
    let began = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let backups = state_root(&host.home)
        .join("backups/merge-discs")
        .join(began.to_string());
    let ran = gate::gated(
        report,
        Feature::MergeDiscs,
        Targets::All,
        &mut std::io::stderr(),
        |intent| {
            import::merge_discs(
                intent,
                &Machine {
                    registry,
                    processes: &processes,
                    interrupted: &interrupted,
                },
                &Request {
                    dry_run: args.dry_run,
                    force: args.force,
                    backups: &backups,
                },
            )
        },
    );
    let Some(result) = ran else {
        return ExitCode::FAILURE;
    };
    let _ = std::io::stdout().write_all(import::text(&result).as_bytes());
    if result.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
