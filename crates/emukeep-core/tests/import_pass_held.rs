//! A system whose importer says its items wait, because a program it must not work beside runs:
//! nothing of that system is touched, archives included, and the next run imports them.

mod support;

use std::path::Path;

use emukeep_core::import::pass::{Found, Importer, Importers, text};
use support::pass::{Rig, fake_7z, found_in};

/// Imports as the fake does, unless `held` says why its items wait.
struct Held(Option<&'static str>);

impl Importer for Held {
    fn import(&self, tree: &Path, _: &str, _: &dyn Fn() -> bool) -> Vec<Found> {
        found_in(tree)
    }

    fn waiting(&self) -> Option<String> {
        self.0.map(str::to_owned)
    }
}

fn importers(held: Option<&'static str>) -> Importers {
    Importers::none()
        .with("ps3", Held(held))
        .with("switch", Held(None))
}

#[test]
fn a_system_whose_items_wait_is_left_untouched_and_the_others_still_import() {
    let rig = Rig::new();
    rig.put("ps3", "Game.ok", "x");
    rig.put("ps3", "Bad.bad", "x");
    rig.put("switch", "Other.ok", "x");

    let go = rig.go().importers(importers(Some("RPCS3 is running")));
    let report = go.run();

    assert_eq!(rig.names("Downloads/ps3"), ["Bad.bad", "Game.ok"]);
    assert!(rig.failed("ps3").is_empty());
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(rig.names("Downloads/switch"), Vec::<String>::new());
    assert_eq!(
        report.waiting,
        ["ps3: RPCS3 is running; its items are left for the next run"]
    );
    assert!(
        rig.log()
            .contains("ps3: RPCS3 is running; its items are left for the next run")
    );
    assert!(
        text(&report).contains("waiting  ps3: RPCS3 is running"),
        "{}",
        text(&report)
    );
}

#[test]
fn an_archive_of_a_system_whose_items_wait_is_not_extracted() {
    let rig = Rig::new();
    let seven = fake_7z(&rig.home(), "");
    rig.put("ps3", "Pack.7z", "Game.ok\n");

    let report = rig
        .go()
        .importers(importers(Some("ES-DE is running")))
        .extractor(&seven.program)
        .run();

    assert!(!seven.calls.exists(), "7z was not run");
    assert_eq!(rig.names("Downloads/ps3"), ["Pack.7z"]);
    assert_eq!(report.waiting.len(), 1);
}

#[test]
fn waiting_alone_sends_no_notification_and_is_not_nothing_to_import() {
    let rig = Rig::new();
    rig.put("ps3", "Game.ok", "x");

    let go = rig.go().importers(importers(Some("RPCS3 is running")));
    let report = go.run();

    assert!(go.notes.as_ref().expect("notes").0.borrow().is_empty());
    assert!(
        !text(&report).contains("nothing to import"),
        "{}",
        text(&report)
    );
    assert!(report.succeeded());
}

#[test]
fn an_empty_watch_folder_of_a_system_whose_items_wait_says_nothing() {
    let rig = Rig::new();
    std::fs::create_dir_all(rig.watch("ps3")).expect("watch folder");

    let report = rig
        .go()
        .importers(importers(Some("RPCS3 is running")))
        .run();

    assert!(report.waiting.is_empty(), "{report:?}");
}

#[test]
fn a_named_path_of_a_system_whose_items_wait_is_left_where_it_is() {
    let rig = Rig::new();
    let path = rig.put("ps3", "Game.ok", "x");

    let report = rig
        .go()
        .importers(importers(Some("RPCS3 is running")))
        .paths(&[&path], None)
        .run();

    assert!(path.exists());
    assert!(report.done.is_empty());
    assert_eq!(report.waiting.len(), 1);
}

#[test]
fn the_next_run_imports_them_once_the_program_is_gone() {
    let rig = Rig::new();
    rig.put("ps3", "Game.ok", "x");
    rig.go()
        .importers(importers(Some("RPCS3 is running")))
        .run();

    let report = rig.go().importers(importers(None)).run();

    assert_eq!(report.done.len(), 1);
    assert!(report.waiting.is_empty());
}
