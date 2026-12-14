//! Global content, which a target reads from a folder: placed after the target's files are saved,
//! and put back with them when anything fails.

mod support;

use std::fs;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, rpcs3_with, run};
use support::doctor::{Fixture, snapshot};

const CONFIG: &str = ".config/rpcs3/config.yml";
const ENTRY: &str = "[\"config.yml\".Core]\n\"PPU Threads\" = 4\n";

/// `rpcs3` that reads content from `~/patches`, and places one file there.
fn placing(entries: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &format!(
            "content_dir = \"~/patches\"\nplace = [\"sub/p.yml\"]\n{}",
            rpcs3_with(entries)
        ),
    );
    fixture.intent_file("files/sub/p.yml", "Version: 1.2\n");
    fixture
}

fn apply(fixture: &Fixture, flags: Flags) -> emukeep_core::apply::Report {
    run(
        fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        flags,
    )
}

#[test]
fn global_content_is_placed_where_the_target_reads_it() {
    let fixture = placing(ENTRY);
    let destination = fixture.home.path().join("patches/sub/p.yml");

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(&destination).expect("placed"),
        "Version: 1.2\n"
    );
    assert!(fixture.home.read(CONFIG).contains("PPU Threads: 4"));
    assert!(
        report.targets[0]
            .changes
            .contains(&Change::Placed { path: destination })
    );
}

#[test]
fn content_that_is_already_there_is_unchanged_and_a_target_with_only_content_is_written() {
    let fixture = placing("");

    let first = apply(&fixture, Flags::default());
    let again = apply(&fixture, Flags::default());

    assert_eq!(first.targets[0].status, Status::Written, "{first:?}");
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_dry_run_lists_where_global_content_would_go_and_places_nothing() {
    let fixture = placing(ENTRY);
    let before = snapshot(fixture.home.path());

    let report = apply(
        &fixture,
        Flags {
            dry_run: true,
            ..Flags::default()
        },
    );

    assert!(report.targets[0].changes.contains(&Change::Placed {
        path: fixture.home.path().join("patches/sub/p.yml")
    }));
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_placement_that_fails_puts_the_saved_files_back_and_names_the_file() {
    let fixture = Fixture::new();
    // The content dir is under a file, which no folder can be made in.
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &format!(
            "content_dir = \"~/.config/rpcs3/config.yml/patches\"\nplace = [\"sub/p.yml\"]\n{}",
            rpcs3_with(ENTRY)
        ),
    );
    fixture.intent_file("files/sub/p.yml", "Version: 1.2\n");
    let before = fixture.home.read(CONFIG);

    let report = apply(&fixture, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("config.yml/patches"), "{reason}");
    assert!(reason.contains("restored"), "{reason}");
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn content_a_target_cannot_take_without_a_game_refuses_it_and_nothing_is_written() {
    // Dolphin keeps codes in a game's file, so a global `place` or `enable` has no home.
    for content in ["place = [\"codes.ini\"]", "enable = [\"60 fps\"]"] {
        let fixture = machine(
            "dolphin-native",
            "dolphin",
            &format!("{content}\n[\"GFX.ini\".Settings]\nShowFPS = true\n"),
        );
        fixture.intent_file("files/codes.ini", "[Gecko]\n$60 fps\n04000000 00000001\n");
        let before = snapshot(fixture.home.path());

        let report = run(&fixture, &registry(&fixture), &[], Flags::default());

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Refused, "{content}: {report:?}");
        let reason = outcome.reason.as_deref().expect("a reason");
        assert!(
            reason.contains("is not supported for this target"),
            "{reason}"
        );
        assert_eq!(snapshot(fixture.home.path()), before, "{content}");
    }
}
