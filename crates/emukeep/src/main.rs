//! Thin CLI entry: parses arguments, runs the checks a command needs, and calls into
//! `emukeep-core`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use emukeep_core::adapters::{AdapterRegistry, Host, SystemProcesses};
use emukeep_core::doctor::{self, Machine, Report};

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
    }
}

/// Every check, on this machine.
fn examine(intent_flag: Option<&Path>) -> Report {
    // Without HOME a `~` path expands to a relative one, which the files check refuses.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let env = |name: &str| std::env::var_os(name);
    doctor::examine(&Machine {
        intent_flag,
        env: &env,
        adapters: &AdapterRegistry::on(Host::from_env(&home, std::env::vars_os())),
        processes: &SystemProcesses::new(),
    })
}
