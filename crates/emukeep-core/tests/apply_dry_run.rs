//! `--dry-run`: the same gate and validation, the changes listed, and nothing written.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, rpcs3_with, run};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, snapshot};

const DRY: Flags = Flags {
    dry_run: true,
    force: false,
};

#[test]
fn a_dry_run_lists_the_files_and_keys_that_would_change_and_writes_nothing() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with(
            "[\"config.yml\".Core]\n\"PPU Threads\" = 4\n\"PPU Debug\" = false\n\"SPU Debug\" = { unset = true }\n",
        ),
    );
    let before = snapshot(fixture.home.path());

    let report = run(
        &fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        DRY,
    );

    assert!(report.dry_run);
    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(
        outcome.changes,
        [Change::Keys {
            path: fixture.home.path().join(".config/rpcs3/config.yml"),
            keys: vec![
                "config.yml › Core › PPU Threads".to_owned(),
                "config.yml › Core › SPU Debug".to_owned()
            ],
        }],
        "PPU Debug already holds false"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_dry_run_runs_the_same_gate_and_validation() {
    let mut fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Core]\n\"PPU Threads\" = 4\n"),
    );
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });
    let dropped = machine(
        "dolphin-native",
        "dolphin",
        "[\"Dolphin.ini\".Core]\nAudioStretch = false\n",
    );

    let running = run(
        &fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        DRY,
    );
    let refused = run(&dropped, &registry(&dropped), &[], DRY);

    assert_eq!(running.targets[0].status, Status::Refused);
    assert_eq!(refused.targets[0].status, Status::Refused);
    assert!(
        refused.targets[0]
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("was dropped in 2506"))
    );
}

#[test]
fn a_dry_run_of_files_that_hold_the_intent_reports_unchanged() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Core]\n\"PPU Threads\" = 2\n"),
    );

    let report = run(
        &fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        DRY,
    );

    assert_eq!(report.targets[0].status, Status::Unchanged);
    assert!(report.targets[0].changes.is_empty());
}

#[test]
fn a_dry_run_lists_the_content_that_would_be_placed_and_enabled_for_a_game() {
    let fixture = machine(
        "duckstation-native",
        "duckstation",
        "[game.SLUS-00594.\"GameSettings.ini\".GPU]\nResolutionScale = 6\n\
         [game.SLUS-00594]\nenable = [\"Mine\"]\nplace = [\"a/patch.cht\"]\n",
    );
    fixture.intent_file("files/a/patch.cht", "[Mine]\n80010000 0001\n");
    let before = snapshot(fixture.home.path());
    let root = fixture.home.path().join(".local/share/duckstation");

    let report = run(&fixture, &registry(&fixture), &[], DRY);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        report.targets[0].changes,
        [
            Change::Keys {
                path: root.join("gamesettings/SLUS-00594.ini"),
                keys: vec!["GameSettings.ini › GPU › ResolutionScale".to_owned()],
            },
            Change::Placed {
                path: root.join("patches/SLUS-00594.cht")
            },
            Change::Enabled {
                game: "SLUS-00594".to_owned(),
                name: "Mine".to_owned()
            },
        ]
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}
