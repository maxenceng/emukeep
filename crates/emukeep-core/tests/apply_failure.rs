//! A save that fails, and a value the target does not keep: the target fails and what was saved
//! is put back.

mod support;

use emukeep_core::adapters::{AdapterRegistry, OpenFile};
use emukeep_core::apply::Status;
use emukeep_core::intent::NativeKey;
use support::apply::{Flags, rpcs3_with, run_admitted};
use support::doctor::Fixture;
use support::hooks::{Forgetting, Hooking, unsavable};

const CONFIG: &str = ".config/rpcs3/config.yml";
const EXTRA: &str = ".config/rpcs3/extra.yml";

/// `rpcs3` with a second file, `extra.yml`, and an entry in each.
fn two_files() -> Fixture {
    let fixture = Fixture::new();
    std::fs::write(fixture.home.path().join(EXTRA), "Video:\n  Scale: 100\n").expect("write");
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with(
            "[\"config.yml\".Core]\n\"PPU Threads\" = 4\n[\"extra.yml\".Video]\nScale = 200\n",
        )
        .replace(
            "[process]",
            "\"extra.yml\" = { path = \"~/.config/rpcs3/extra.yml\", format = \"yaml\" }\n[process]",
        ),
    );
    fixture
}

#[test]
fn a_save_that_fails_midway_restores_the_files_saved_before_and_names_the_one_that_failed() {
    let fixture = two_files();
    let before = (fixture.home.read(CONFIG), fixture.home.read(EXTRA));
    let config = fixture.home.path().join(CONFIG);
    let source = Hooking::new(
        AdapterRegistry::new(fixture.home.path()),
        move |file, open| {
            if file == "extra.yml" {
                unsavable(open, &config)
            } else {
                open
            }
        },
    );

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("not-a-folder/file"),
        "names the file: {reason}"
    );
    assert!(reason.contains("restored"), "{reason}");
    assert!(!report.succeeded());
    assert_eq!(
        (fixture.home.read(CONFIG), fixture.home.read(EXTRA)),
        before,
        "config.yml was saved first and is put back"
    );
}

#[test]
fn a_value_that_does_not_read_back_as_staged_fails_and_restores() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with("[\"config.yml\".Core]\n\"PPU Threads\" = 4\n"),
    );
    let before = fixture.home.read(CONFIG);
    // Once the file is saved, the target reads the key as absent: it dropped the value.
    let source = Hooking::new(AdapterRegistry::new(fixture.home.path()), |_, open| {
        if open.original.contains("PPU Threads: 4") {
            OpenFile {
                codec: Box::new(Forgetting {
                    inner: open.codec,
                    key: NativeKey::new("config.yml", Some("Core"), "PPU Threads"),
                }),
                ..open
            }
        } else {
            open
        }
    });

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("codec did not keep the value"),
        "says what a mismatch means, not that the emulator refused: {reason}"
    );
    assert!(reason.contains("PPU Threads"), "{reason}");
    assert_eq!(fixture.home.read(CONFIG), before, "put back");
}

#[test]
fn a_value_that_reads_back_as_staged_passes() {
    let fixture = two_files();

    let report = run_admitted(
        &fixture,
        &AdapterRegistry::new(fixture.home.path()),
        Flags::default(),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
}

#[test]
fn a_file_that_cannot_be_read_before_the_first_write_refuses_the_target_and_writes_nothing() {
    let fixture = two_files();
    let before = (fixture.home.read(CONFIG), fixture.home.read(EXTRA));
    // A folder where `extra.yml` is staged: reading it before saving fails, and not as absent.
    let folder = fixture.home.path().join(".config/rpcs3");
    let source = Hooking::new(
        AdapterRegistry::new(fixture.home.path()),
        move |file, open| {
            if file == "extra.yml" {
                OpenFile {
                    path: folder.clone(),
                    ..open
                }
            } else {
                open
            }
        },
    );

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("nothing was written"), "{reason}");
    assert!(outcome.changes.is_empty(), "{outcome:?}");
    assert!(!report.succeeded());
    assert_eq!(
        (fixture.home.read(CONFIG), fixture.home.read(EXTRA)),
        before
    );
}
