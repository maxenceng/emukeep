//! `apply` writes the keys the intent names into a target's files, and nothing else.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::Status;
use support::apply::{Flags, rpcs3_with, run};
use support::doctor::Fixture;

const CONFIG: &str = ".config/rpcs3/config.yml";

#[test]
fn a_key_the_intent_sets_is_written_and_every_other_line_stays() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Core]\n\"PPU Threads\" = 4\n"),
    );
    let before = fixture.home.read(CONFIG);

    let report = run(
        &fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        Flags::default(),
    );

    assert_eq!(report.targets.len(), 1);
    assert_eq!(report.targets[0].target, "rpcs3");
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let after = fixture.home.read(CONFIG);
    assert_eq!(after, before.replace("PPU Threads: 2", "PPU Threads: 4"));
}

#[test]
fn an_unset_removes_its_key_and_only_its_key() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Core]\n\"PPU Debug\" = { unset = true }\n"),
    );
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        before.replace("  PPU Debug: false\n", "")
    );
}

#[test]
fn files_that_already_hold_the_intent_are_left_byte_identical_and_reported_unchanged() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with(
            "[\"config.yml\".Core]\n\"PPU Threads\" = 2\n\"No Such Key\" = { unset = true }\n",
        ),
    );
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(report.succeeded());
    assert_eq!(fixture.home.read(CONFIG), before);
}

fn registry(fixture: &Fixture) -> AdapterRegistry {
    AdapterRegistry::new(fixture.home.path())
}

#[test]
fn a_profile_scoped_entry_is_not_written_for_launch_picks_the_profile() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", &rpcs3_with(""));
    fixture.intent_file(
        "emukeep.toml",
        "[profile.default]\n[profile.default.rpcs3.\"config.yml\".Core]\n\"PPU Threads\" = 9\n",
    );
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn the_config_a_new_rpcs3_writes_takes_a_key_and_a_second_run_changes_nothing() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Video]\n\"Resolution Scale\" = 200\n"),
    );
    let new = support::read(&support::fixtures().join("codec/machine/rpcs3-new/config.yml"));
    std::fs::write(fixture.home.path().join(CONFIG), &new).unwrap();
    let written = new.replace("Resolution Scale: 100", "Resolution Scale: 200");

    for status in [Status::Written, Status::Unchanged] {
        let report = run(&fixture, &registry(&fixture), &[], Flags::default());

        assert_eq!(report.targets[0].status, status, "{report:?}");
        assert_eq!(fixture.home.read(CONFIG), written);
    }
}
