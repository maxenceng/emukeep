//! `import <path>…`: the named items are imported now, without the wait to settle, in the system of
//! the watch folder they are in or the one named; a path in no watch folder, a download that is
//! not finished and a system with no importer are refused before anything is touched.

mod support;

use std::fs;
use std::time::Duration;

use support::pass::{Rig, fake_7z};

#[test]
fn a_named_item_is_imported_at_once_without_waiting_for_it_to_settle() {
    let rig = Rig::new();
    let fresh = rig.put_aged("switch", "Fresh.ok", "x", Duration::from_secs(1));
    let other = rig.put_aged("switch", "Other.ok", "x", Duration::from_secs(1));

    let go = rig.go().importing(&["switch"]).paths(&[&fresh], None);
    let report = go.run();

    assert_eq!(report.done, ["imported Fresh.ok"]);
    assert_eq!(go.clock.sleeps(), 0, "no waiting");
    assert!(other.exists(), "only what was named");
    assert_eq!(rig.trashed(), ["Fresh.ok"]);
}

#[test]
fn a_path_outside_every_watch_folder_needs_a_system() {
    let rig = Rig::new();
    let elsewhere = rig.path("Elsewhere/Game.ok");
    fs::create_dir_all(elsewhere.parent().expect("parent")).expect("folder");
    fs::write(&elsewhere, "x").expect("file");

    let refused = rig
        .go()
        .importing(&["switch"])
        .paths(&[&elsewhere], None)
        .run();
    assert!(!refused.succeeded());
    let why = refused.refused.expect("refused");
    assert!(why.contains("is in no watch folder"), "{why}");
    assert!(why.contains("--system"), "{why}");
    assert!(elsewhere.exists());

    let report = rig
        .go()
        .importing(&["switch"])
        .paths(&[&elsewhere], Some("switch"))
        .run();
    assert_eq!(report.done, ["imported Game.ok"]);
}

#[test]
fn a_partial_download_a_later_volume_a_missing_file_and_an_unknown_system_are_refused() {
    let rig = Rig::new();
    let part = rig.put("switch", "Game.nsp.part", "x");
    let aria = rig.put("switch", "Game.nsp", "x");
    rig.put("switch", "Game.nsp.aria2", "x");
    let later = rig.put("switch", "Game.part2.rar", "x");
    let gone = rig.watch("switch").join("Gone.ok");
    let fine = rig.put("switch", "Fine.ok", "x");

    for (path, needle) in [
        (&part, "not finished"),
        (&aria, "not finished"),
        (&later, "later volume"),
        (&gone, "cannot be read"),
    ] {
        let report = rig
            .go()
            .importing(&["switch"])
            .paths(&[&fine, path], None)
            .run();
        let why = report.refused.expect("refused");
        assert!(why.contains(needle), "{why}");
    }
    let report = rig
        .go()
        .importing(&["switch"])
        .paths(&[&fine], Some("xbox"))
        .run();
    assert!(
        report
            .refused
            .expect("refused")
            .contains("no system `xbox`")
    );
    assert!(
        fine.exists(),
        "a refusal touches nothing, not even the good paths"
    );
    assert!(rig.trashed().is_empty());
}

#[test]
fn a_system_with_no_importer_is_refused_and_its_files_stay() {
    let rig = Rig::new();
    let file = rig.put("ps4", "Game.ok", "x");

    let report = rig.go().importing(&["switch"]).paths(&[&file], None).run();

    assert!(
        report
            .refused
            .expect("refused")
            .contains("ps4 is not supported yet")
    );
    assert!(file.exists());
}

#[test]
fn a_named_archive_is_extracted_with_its_volumes() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    let first = rig.put_aged(
        "switch",
        "Game.part1.rar",
        "Game.ok\n",
        Duration::from_secs(1),
    );
    rig.put_aged("switch", "Game.part2.rar", "x", Duration::from_secs(1));

    let report = rig
        .go()
        .importing(&["switch"])
        .extractor(&seven.program)
        .paths(&[&first], None)
        .run();

    assert_eq!(report.done, ["imported Game.ok"]);
    assert_eq!(rig.trashed(), ["Game.part1.rar", "Game.part2.rar"]);
}
