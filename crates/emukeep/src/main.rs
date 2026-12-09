//! Thin CLI entry: parses arguments and calls into `emukeep-core`.

use clap::Parser;

/// Keeps your emulator settings across frontend resets, updates and controller changes.
#[derive(Parser)]
#[command(version = emukeep_core::VERSION)]
struct Cli {}

fn main() {
    Cli::parse();
}
