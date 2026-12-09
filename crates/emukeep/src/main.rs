//! Thin CLI entry: parses arguments and calls into `emukeep-core`.

use std::path::PathBuf;

use clap::Parser;

/// Keeps your emulator settings across frontend resets, updates and controller changes.
#[derive(Parser)]
#[command(version = emukeep_core::VERSION)]
struct Cli {
    /// The intent dir. Otherwise EMUKEEP_INTENT, then $XDG_CONFIG_HOME/emukeep, then ~/.config/emukeep.
    #[arg(long, global = true, value_name = "DIR")]
    #[expect(
        dead_code,
        reason = "no command reads the intent yet; the first one passes it to intent::locate"
    )]
    intent: Option<PathBuf>,
}

fn main() {
    Cli::parse();
}
