//! Which targets an apply run acts on: all of the intent's, or the ones named.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::{Report, Status};
use support::apply::{Flags, add_demo, rpcs3_with, run};
use support::doctor::Fixture;

const RPCS3_CONFIG: &str = ".config/rpcs3/config.yml";
const DEMO_CONFIG: &str = ".config/demo/config.yml";

/// A machine with two generic targets, each with one entry to write.
fn two_targets() -> Fixture {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Core]\n\"PPU Threads\" = 4\n"),
    );
    add_demo(&fixture);
    fixture
}

fn apply(fixture: &Fixture, names: &[&str]) -> Report {
    run(
        fixture,
        &AdapterRegistry::new(fixture.home.path()),
        names,
        Flags::default(),
    )
}

fn statuses(report: &Report) -> Vec<(&str, Status)> {
    report
        .targets
        .iter()
        .map(|t| (t.target.as_str(), t.status))
        .collect()
}

#[test]
fn with_no_names_every_target_of_the_intent_is_applied() {
    let fixture = two_targets();

    let report = apply(&fixture, &[]);

    assert_eq!(
        statuses(&report),
        [("demo", Status::Written), ("rpcs3", Status::Written)]
    );
    assert!(fixture.home.read(DEMO_CONFIG).contains("Scale: 200"));
    assert!(fixture.home.read(RPCS3_CONFIG).contains("PPU Threads: 4"));
}

#[test]
fn with_names_only_those_targets_are_applied() {
    let fixture = two_targets();

    let report = apply(&fixture, &["demo"]);

    assert_eq!(statuses(&report), [("demo", Status::Written)]);
    assert!(fixture.home.read(DEMO_CONFIG).contains("Scale: 200"));
    assert!(fixture.home.read(RPCS3_CONFIG).contains("PPU Threads: 2"));
}

#[test]
fn a_name_the_intent_does_not_hold_is_refused_and_the_run_fails() {
    let fixture = two_targets();

    let report = apply(&fixture, &["demo", "nope"]);

    assert_eq!(
        statuses(&report),
        [("demo", Status::Written), ("nope", Status::Refused)]
    );
    assert_eq!(
        report.targets[1].reason.as_deref(),
        Some("the intent has no target `nope`")
    );
    assert!(!report.succeeded());
}

#[test]
fn a_name_given_twice_is_applied_once() {
    let fixture = two_targets();

    let report = apply(&fixture, &["demo", "demo"]);

    assert_eq!(statuses(&report), [("demo", Status::Written)]);
}

#[test]
fn a_refused_target_does_not_stop_the_others_and_the_run_fails() {
    let mut fixture = two_targets();
    fixture.processes = Box::new(support::contract::FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });

    let report = apply(&fixture, &[]);

    assert_eq!(
        statuses(&report),
        [("demo", Status::Written), ("rpcs3", Status::Refused)]
    );
    assert!(!report.succeeded());
    assert!(fixture.home.read(DEMO_CONFIG).contains("Scale: 200"));
    assert!(fixture.home.read(RPCS3_CONFIG).contains("PPU Threads: 2"));
}

#[test]
fn a_failed_target_does_not_stop_the_others_and_the_run_fails() {
    let fixture = two_targets();
    let config = fixture.home.path().join(RPCS3_CONFIG);
    let source = support::hooks::Hooking::new(
        AdapterRegistry::new(fixture.home.path()),
        move |file, open| {
            // Only the rpcs3 config is made unsavable: the demo's is `config.yml` too, so tell
            // them apart by what they hold.
            if file == "config.yml" && open.original.contains("PPU Threads") {
                support::hooks::unsavable(open, &config)
            } else {
                open
            }
        },
    );

    let report = support::apply::run_admitted(&fixture, &source, Flags::default());

    assert_eq!(
        statuses(&report),
        [("demo", Status::Written), ("rpcs3", Status::Failed)]
    );
    assert!(!report.succeeded());
    assert!(fixture.home.read(DEMO_CONFIG).contains("Scale: 200"));
}
