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
