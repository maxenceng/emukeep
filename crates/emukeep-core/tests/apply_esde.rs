//! `apply` on the ES-DE target: files placed into `custom_systems/`, a symlink there replaced by
//! the file, and ES-DE running refusing the target.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::{Change, Report, Status};
use support::apply::{Flags, run};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, snapshot};
use support::homes::Home;

const SYSTEMS: &str = "<systemList/>\n";

/// The ES-DE fixture home that places `es_systems.xml` and `es_find_rules.xml`.
fn esde() -> Fixture {
    let fixture = Fixture {
        home: Home::from_fixture("esde"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file(
        "emukeep.toml",
        "[frontend.esde]\nplace = [\"es_systems.xml\", \"es_find_rules.xml\"]\n",
    );
    fixture.intent_file("files/es_systems.xml", SYSTEMS);
    fixture.intent_file("files/es_find_rules.xml", "<ruleList/>\n");
    fixture
}

fn apply(fixture: &Fixture, flags: Flags) -> Report {
    run(
        fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        flags,
    )
}

fn custom(fixture: &Fixture, name: &str) -> PathBuf {
    fixture.home.path().join("ES-DE/custom_systems").join(name)
}

/// A symlink at `destination` to a file holding `text`, as the author's old install leaves them.
fn link_to(fixture: &Fixture, destination: &Path, text: &str) -> PathBuf {
    let target = fixture
        .home
        .path()
        .join("old-setup")
        .join(destination.file_name().expect("a name"));
    fs::create_dir_all(target.parent().expect("a parent")).expect("create dirs");
    fs::write(&target, text).expect("write the target");
    fs::create_dir_all(destination.parent().expect("a parent")).expect("create dirs");
    symlink(&target, destination).expect("link the destination");
    target
}

#[test]
fn files_are_placed_in_custom_systems_and_a_second_run_changes_nothing() {
    let fixture = esde();

    let first = apply(&fixture, Flags::default());
    let again = apply(&fixture, Flags::default());

    let outcome = &first.targets[0];
    assert_eq!(outcome.status, Status::Written, "{first:?}");
    assert_eq!(
        fs::read_to_string(custom(&fixture, "es_systems.xml")).expect("placed"),
        SYSTEMS
    );
    assert_eq!(
        outcome.changes,
        [
            Change::Placed {
                path: custom(&fixture, "es_systems.xml")
            },
            Change::Placed {
                path: custom(&fixture, "es_find_rules.xml")
            },
        ]
    );
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_symlink_at_the_destination_is_replaced_by_the_file_and_its_target_is_left_alone() {
    let fixture = esde();
    let target = link_to(
        &fixture,
        &custom(&fixture, "es_systems.xml"),
        "an older file",
    );

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let destination = custom(&fixture, "es_systems.xml");
    assert!(
        fs::symlink_metadata(&destination)
            .expect("stat")
            .file_type()
            .is_file(),
        "the link is replaced"
    );
    assert_eq!(fs::read_to_string(&destination).expect("read"), SYSTEMS);
    assert_eq!(
        fs::read_to_string(target).expect("read the target"),
        "an older file"
    );
}

#[test]
fn a_symlink_to_a_file_that_already_holds_the_same_bytes_is_still_replaced() {
    let fixture = esde();
    let target = link_to(&fixture, &custom(&fixture, "es_systems.xml"), SYSTEMS);
    link_to(
        &fixture,
        &custom(&fixture, "es_find_rules.xml"),
        "<ruleList/>\n",
    );

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    for name in ["es_systems.xml", "es_find_rules.xml"] {
        let meta = fs::symlink_metadata(custom(&fixture, name)).expect("stat");
        assert!(
            meta.file_type().is_file(),
            "{name} is the file, not the link"
        );
    }
    assert_eq!(
        fs::read_to_string(target).expect("read the target"),
        SYSTEMS
    );
    assert_eq!(
        apply(&fixture, Flags::default()).targets[0].status,
        Status::Unchanged
    );
}

#[test]
fn a_dry_run_says_a_link_would_be_replaced_and_leaves_it() {
    let fixture = esde();
    link_to(&fixture, &custom(&fixture, "es_systems.xml"), SYSTEMS);
    let before = snapshot(fixture.home.path());

    let report = apply(
        &fixture,
        Flags {
            dry_run: true,
            ..Flags::default()
        },
    );

    assert!(report.targets[0].changes.contains(&Change::Placed {
        path: custom(&fixture, "es_systems.xml")
    }));
    assert!(
        fs::symlink_metadata(custom(&fixture, "es_systems.xml"))
            .expect("stat")
            .file_type()
            .is_symlink()
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn es_de_running_refuses_the_target_even_with_force_and_places_nothing() {
    let mut fixture = esde();
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["es-de"],
        flatpak: vec![],
    });
    let before = snapshot(fixture.home.path());

    for force in [false, true] {
        let report = apply(
            &fixture,
            Flags {
                force,
                ..Flags::default()
            },
        );

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Refused, "{report:?}");
        assert_eq!(
            outcome.reason.as_deref(),
            Some(
                "esde is running: close it first, as it would overwrite what apply writes when it exits"
            )
        );
        assert_eq!(snapshot(fixture.home.path()), before);
    }
}

#[test]
fn a_placement_that_fails_after_a_link_was_replaced_puts_the_link_back() {
    let fixture = esde();
    let target = link_to(
        &fixture,
        &custom(&fixture, "es_systems.xml"),
        "an older file",
    );
    // The second file cannot be placed: a file is where its folder would be made.
    fixture.intent_file(
        "emukeep.toml",
        "[frontend.esde]\nplace = [\"es_systems.xml\", \"sub/es_find_rules.xml\"]\n",
    );
    fixture.intent_file("files/sub/es_find_rules.xml", "<ruleList/>\n");
    fs::write(custom(&fixture, "sub"), "in the way").expect("a file where a folder goes");

    let report = apply(&fixture, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    let destination = custom(&fixture, "es_systems.xml");
    assert!(
        fs::symlink_metadata(&destination)
            .expect("stat")
            .file_type()
            .is_symlink(),
        "the link is back"
    );
    assert_eq!(fs::read_link(&destination).expect("read the link"), target);
    assert_eq!(
        fs::read_to_string(&target).expect("read the target"),
        "an older file"
    );
}

#[test]
fn a_home_with_no_es_de_folder_is_skipped() {
    let fixture = esde();
    fs::remove_dir_all(fixture.home.path().join("ES-DE")).expect("remove the folder");

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Skipped, "{report:?}");
}
