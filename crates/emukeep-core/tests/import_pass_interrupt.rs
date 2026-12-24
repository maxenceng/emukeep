//! Ctrl-C and SIGTERM (a stopped service) during a run: each item is either fully imported or still
//! in its watch folder, the scratch folder is removed, and nothing after it is touched.

mod support;

use std::fs;
use std::path::Path;

use emukeep_core::import::pass::text;
use support::pass::{Rig, fake_7z};

#[test]
fn an_interruption_during_extraction_stops_7z_removes_the_scratch_and_leaves_the_archive() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let marker = tools.path().join("started");
    let pid = tools.path().join("pid");
    let seven = fake_7z(
        tools.path(),
        &format!(
            "printf '%s' $$ > {pid}\n: > {marker}\nexec /bin/sleep 30",
            pid = pid.display(),
            marker = marker.display()
        ),
    );
    rig.put("switch", "A.zip", "Game.ok\n");
    rig.put("switch", "A.part2.rar", "x");
    rig.put("switch", "Z.ok", "x");
    let began = std::time::Instant::now();

    let go = rig
        .go()
        .importing(&["switch"])
        .extractor(&seven.program)
        .interrupted_when({
            let marker = marker.clone();
            move || marker.exists()
        });
    let report = go.run();

    assert!(began.elapsed().as_secs() < 10, "{:?}", began.elapsed());
    assert!(report.interrupted);
    assert!(report.succeeded());
    assert_eq!(
        rig.names("Downloads/switch"),
        ["A.part2.rar", "A.zip", "Z.ok"],
        "the archive and its part are where they were, no scratch is left, and Z is not reached"
    );
    assert!(rig.trashed().is_empty());
    assert!(rig.failed("switch").is_empty());
    assert!(go.seen.borrow().is_empty());
    let pid = fs::read_to_string(&pid).expect("7z noted its pid");
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists(),
        "7z ({pid}) is stopped and reaped"
    );
    assert!(text(&report).contains("interrupted"), "{}", text(&report));
}

#[test]
fn an_interruption_during_an_import_leaves_that_item_in_its_watch_folder() {
    let rig = Rig::new();
    rig.put("switch", "A.ok", "x");
    rig.put("switch", "B.stop", "x");
    rig.put("switch", "C.ok", "x");

    let go = rig.go().importing(&["switch"]);
    let seen = go.seen.clone();
    let go = go.interrupted_when(move || seen.borrow().iter().any(|call| call.0 == "B.stop"));
    let report = go.run();

    assert!(report.interrupted);
    assert_eq!(
        report.done,
        ["imported A.ok"],
        "the one before is fully imported"
    );
    assert_eq!(rig.trashed(), ["A.ok"]);
    assert_eq!(rig.names("Downloads/switch"), ["B.stop", "C.ok"]);
    assert!(
        rig.failed("switch").is_empty(),
        "an interrupted item did not fail"
    );
}

#[test]
fn an_interruption_during_the_import_of_an_archive_leaves_it_and_removes_the_scratch() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Pack.part1.rar", "a.ok\nb.stop\n");
    rig.put("switch", "Pack.part2.rar", "x");

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    let seen = go.seen.clone();
    // The signal comes once the importer is at work on the extracted tree.
    let go = go.interrupted_when(move || !seen.borrow().is_empty());
    let report = go.run();

    assert!(report.interrupted);
    assert_eq!(go.seen.borrow().len(), 1, "the importer was reached");
    assert_eq!(
        rig.names("Downloads/switch"),
        ["Pack.part1.rar", "Pack.part2.rar"]
    );
    assert!(rig.trashed().is_empty());
    assert!(rig.failed("switch").is_empty());
}

#[test]
fn a_run_interrupted_between_items_stops_there_with_the_last_one_whole() {
    let rig = Rig::new();
    rig.put("switch", "A.ok", "x");
    rig.put("switch", "B.ok", "x");

    let go = rig.go().importing(&["switch"]);
    let seen = go.seen.clone();
    let go = go.interrupted_when(move || !seen.borrow().is_empty());
    let report = go.run();

    assert!(report.interrupted);
    assert_eq!(report.done, ["imported A.ok"]);
    assert_eq!(rig.trashed(), ["A.ok"]);
    assert_eq!(rig.names("Downloads/switch"), ["B.ok"]);
}
