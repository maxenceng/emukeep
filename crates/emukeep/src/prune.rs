//! `emukeep prune`: the `apply` context judges each target's per-game files and this crate is where
//! it meets the `update` context's store, which keeps what `--apply` changes: the `apply` context
//! may not read the other, so it is handed a [`Backups`] port.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use emukeep_core::adapters::SystemProcesses;
use emukeep_core::apply::prune::{self, Backups, Machine, Request};
use emukeep_core::doctor::{Feature, Report, Targets};
use emukeep_core::update::{Backup, PRUNE_BACKUPS, Store, UNKNOWN, run_name};

use crate::{gate, host, paths, registry};

/// What `prune` was asked.
pub struct Args<'a> {
    pub targets: &'a [String],
    pub apply: bool,
    pub force: bool,
    pub json: bool,
}

/// `update`'s store, as `prune` keeps its backups in it: `backups/prune/<run>/<target>/`, a
/// manifest with the paths and a numbered copy of each file.
struct StoreBackups {
    store: Store,
    run: String,
    folder: PathBuf,
}

impl StoreBackups {
    fn new(home: &Path) -> Self {
        let store = Store::at(&paths::state_root(home));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let base = run_name(now);
        let parent = store.backups().join(PRUNE_BACKUPS);
        // Two runs in one second do not share a folder.
        let name = (0..)
            .map(|at| {
                if at == 0 {
                    base.clone()
                } else {
                    format!("{base}-{at}")
                }
            })
            .find(|name| !parent.join(name).exists())
            .unwrap_or(base);
        Self {
            folder: parent.join(&name),
            run: format!("{PRUNE_BACKUPS}/{name}"),
            store,
        }
    }
}

impl Backups for StoreBackups {
    fn keep(&self, target: &str, files: &[PathBuf]) -> Result<(), String> {
        Backup::take(&self.store, &self.run, target, UNKNOWN, files, &[]).map(|_| ())
    }

    fn folder(&self) -> &Path {
        &self.folder
    }
}

/// `prune`, once the intent loads: each target is gated on its own, as `apply`'s are.
pub fn run(report: &Report, args: &Args<'_>) -> ExitCode {
    let adapters = registry();
    let host = host();
    let processes = SystemProcesses::new();
    let backups = StoreBackups::new(&host.home);
    let gate_of = |name: &str| report.admission(name);
    let ran = gate::gated(
        report,
        Feature::Apply,
        Targets::Each,
        &mut std::io::stderr(),
        |intent| {
            Ok::<_, String>(prune::run(
                intent,
                &Machine {
                    adapters: &adapters,
                    processes: &processes,
                    gate: &gate_of,
                    catalog: &adapters,
                    backups: &backups,
                },
                &Request {
                    targets: args.targets,
                    apply: args.apply,
                    force: args.force,
                },
            ))
        },
    );
    let result = match ran {
        Some(Ok(result)) => result,
        Some(Err(reason)) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
        None => return ExitCode::FAILURE,
    };
    let out = if args.json {
        prune::json(&result)
    } else {
        prune::text(&result)
    };
    let _ = std::io::stdout().write_all(out.as_bytes());
    if result.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
