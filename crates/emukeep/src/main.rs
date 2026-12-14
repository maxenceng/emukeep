//! Thin CLI entry: parses arguments, runs the checks a command needs, and calls into
//! `emukeep-core`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use emukeep_core::adapters::{AdapterRegistry, Host, SystemProcesses};
use emukeep_core::apply::{self, Request};
use emukeep_core::doctor::{self, Feature, Machine, Report, Targets};

mod automap;
mod gate;

/// Keeps your emulator settings across frontend resets, updates and controller changes.
#[derive(Parser)]
#[command(version = emukeep_core::VERSION, subcommand_required = true, arg_required_else_help = true)]
struct Cli {
    /// The intent dir. Otherwise EMUKEEP_INTENT, then $XDG_CONFIG_HOME/emukeep, then ~/.config/emukeep.
    #[arg(long, global = true, value_name = "DIR")]
    intent: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Report, per feature, whether it can be used here and what is missing. Changes nothing.
    Doctor {
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Write the intent into each target's own files. A target that runs, or whose checks fail,
    /// is refused and left as it is; the others are still applied.
    Apply {
        /// The targets to apply; every target of the intent when none is named.
        #[arg(value_name = "TARGET")]
        targets: Vec<String>,
        /// List what would change, after the same checks, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Write a target even when the running processes cannot be listed, so whether it runs is
        /// not known. A target known to run is refused all the same.
        #[arg(long)]
        force: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let report = examine(cli.intent.as_deref());
    match cli.command {
        Command::Doctor { json } => {
            let out = if json {
                doctor::json(&report)
            } else {
                doctor::text(&report)
            };
            // A closed stdout (`emukeep doctor | head`) still exits with the report's code.
            let _ = std::io::stdout().write_all(out.as_bytes());
            if report.is_ready() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Command::Apply {
            targets,
            dry_run,
            force,
            json,
        } => apply(&report, &targets, dry_run, force, json),
    }
}

/// The adapters of this machine.
fn registry() -> AdapterRegistry {
    // Without HOME a `~` path expands to a relative one, which the files check refuses.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    AdapterRegistry::on(Host::from_env(&home, std::env::vars_os()))
}

/// Every check, on this machine.
fn examine(intent_flag: Option<&Path>) -> Report {
    let env = |name: &str| std::env::var_os(name);
    let registry = registry();
    doctor::examine(&Machine {
        intent_flag,
        env: &env,
        adapters: &registry,
        processes: &SystemProcesses::new(),
        automap: automap::finding(&registry.emudeck()),
    })
}

/// `apply`, once the intent loads: each target is gated on its own, so one with no install does
/// not stop the others.
fn apply(report: &Report, targets: &[String], dry_run: bool, force: bool, json: bool) -> ExitCode {
    let adapters = registry();
    let processes = SystemProcesses::new();
    let gate = |name: &str| report.admission(name);
    let machine = apply::Machine {
        adapters: &adapters,
        processes: &processes,
        gate: &gate,
    };
    let request = Request {
        targets,
        dry_run,
        force,
    };
    let ran = gate::gated(
        report,
        Feature::Apply,
        Targets::Each,
        &mut std::io::stderr(),
        |intent| apply::run(intent, &machine, &request),
    );
    let Some(result) = ran else {
        return ExitCode::FAILURE;
    };
    let out = if json {
        apply::json(&result)
    } else {
        apply::text(&result)
    };
    let _ = std::io::stdout().write_all(out.as_bytes());
    if result.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
