//! `merge-discs` after each import run, through the same `import::merge_discs` call: it merges what
//! is there to merge, and a refusal (ES-DE running) is logged and does not fail the import.

mod support;

use std::fs;
use std::path::Path;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::import;
use emukeep_core::import::pass::{
    self, Importers, Limits, Machine, Merge, Paths, Report, Request, Selection, SystemClock,
};
use emukeep_core::import::trash::Trash;
use support::esde::{Rig, Running};
use support::pass::intent_of;

fn run(rig: &Rig, running: &Running, interrupted: &dyn Fn() -> bool) -> (Report, String) {
    let registry = AdapterRegistry::on(Host {
        path: vec![rig.path("usr/bin")],
        ..Host::at(rig.home())
    });
    let merge_machine = import::Machine {
        registry: &registry,
        processes: running,
        interrupted,
    };
    let backups = rig.path("backups");
    let merge_request = import::Request {
        dry_run: false,
        force: false,
        backups: &backups,
    };
    let trash_home = rig.path(".local/share/Trash");
    let device = |_: &Path| Some(1);
    let now = std::time::SystemTime::now;
    let trash = Trash::at(&trash_home, 1000, &device, &now);
    let importers = Importers::none();
    let (lock, log) = (rig.path("state/import.lock"), rig.path("state/import.log"));
    let report = pass::run(
        &intent_of(""),
        &Machine {
            importers: &importers,
            clock: &SystemClock,
            trash: &trash,
            extractor: None,
            notify: None,
            interrupted,
            merge: Some(Merge {
                machine: &merge_machine,
                request: &merge_request,
            }),
            limits: Limits::default(),
        },
        &Request {
            paths: Paths {
                home: rig.home(),
                lock: &lock,
                log: &log,
            },
            selection: Selection::Watching,
        },
    );
    (report, fs::read_to_string(&log).unwrap_or_default())
}

fn two_discs() -> Rig {
    let rig = Rig::new();
    rig.rom("psx", "Chrono Cross (USA) (Disc 1).chd");
    rig.rom("psx", "Chrono Cross (USA) (Disc 2).chd");
    rig.gamelist(
        "psx",
        Some("DuckStation (Standalone)"),
        &[
            ("Chrono Cross (USA) (Disc 1).chd", "Chrono Cross (Disc 1)"),
            ("Chrono Cross (USA) (Disc 2).chd", "Chrono Cross (Disc 2)"),
        ],
    );
    rig
}

#[test]
fn merge_discs_runs_after_the_run_through_the_same_call() {
    let rig = two_discs();

    let (report, log) = run(&rig, &Running(Some(Vec::new())), &|| false);

    assert!(rig.exists("roms/psx/Chrono Cross (USA).m3u/Chrono Cross (USA).m3u"));
    assert!(report.succeeded());
    assert!(
        report
            .merge
            .as_deref()
            .is_some_and(|said| said.contains("merged")),
        "{report:?}"
    );
    assert!(log.contains("merge-discs"), "{log}");
}

#[test]
fn a_refusal_because_es_de_runs_is_logged_and_does_not_fail_the_import() {
    let rig = two_discs();

    let (report, log) = run(&rig, &Running(Some(vec!["es-de"])), &|| false);

    assert!(report.succeeded(), "{report:?}");
    assert!(
        report
            .merge
            .as_deref()
            .is_some_and(|said| said.contains("ES-DE is running")),
        "{report:?}"
    );
    assert!(log.contains("ES-DE is running"), "{log}");
    assert!(
        rig.exists("roms/psx/Chrono Cross (USA) (Disc 1).chd"),
        "nothing merged"
    );
}

#[test]
fn an_interrupted_run_does_not_start_merge_discs() {
    let rig = two_discs();

    let (report, _) = run(&rig, &Running(Some(Vec::new())), &|| true);

    assert!(report.interrupted);
    assert!(report.merge.is_none());
    assert!(rig.exists("roms/psx/Chrono Cross (USA) (Disc 1).chd"));
}
