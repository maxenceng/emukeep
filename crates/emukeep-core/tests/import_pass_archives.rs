//! Archives in a watch folder, with a fake `7z`: which volumes are extracted and when, what becomes
//! of an archive that extracts, one that does not and one with nothing usable in it, and the
//! scratch folder every extraction is done in.

mod support;

use std::fs;
use std::time::Duration;

use emukeep_core::import::pass::text;
use support::pass::{Rig, changed_at, fake_7z, start};

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn an_archive_is_extracted_into_a_scratch_folder_beside_it_and_its_files_go_to_the_importer() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Game_One.zip", "Game.ok\nreadme.nfo\n");

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    let report = go.run();

    let calls = fs::read_to_string(&seven.calls).expect("7z ran");
    let watch = rig.watch("switch");
    assert_eq!(calls.lines().count(), 1, "{calls}");
    assert!(
        calls.starts_with(&format!("x -y -o{}/.emukeep-import-", watch.display())),
        "the scratch is a hidden folder in the watch folder, on its filesystem: {calls}"
    );
    assert!(
        calls
            .trim_end()
            .ends_with(&format!("{}/Game_One.zip", watch.display())),
        "{calls}"
    );
    assert_eq!(
        go.seen.borrow()[0].1,
        "Game One",
        "the importer is given the archive's title"
    );
    assert!(
        go.seen.borrow()[0].0.starts_with(".emukeep-import-"),
        "and the extracted tree"
    );
    assert_eq!(report.done, ["imported Game.ok"]);
    assert_eq!(rig.trashed(), ["Game_One.zip"], "the archive is consumed");
    assert!(rig.names("Downloads/switch").is_empty(), "scratch removed");
    assert!(
        rig.log()
            .contains("ignored 1 extra file(s) from Game_One.zip (e.g. readme.nfo)"),
        "{}",
        rig.log()
    );
}

#[test]
fn a_multi_part_archive_is_extracted_from_its_first_part_and_every_part_is_consumed() {
    for (first, later) in [
        ("Game.part1.rar", vec!["Game.part2.rar", "Game.part3.rar"]),
        ("Game.rar", vec!["Game.r00", "Game.r01"]),
        ("Game.7z.001", vec!["Game.7z.002", "Game.7z.003"]),
        ("Game.zip.001", vec!["Game.zip.002"]),
        ("Game.001", vec!["Game.002", "Game.003"]),
    ] {
        let rig = Rig::new();
        let tools = tempfile::tempdir().expect("tools");
        let seven = fake_7z(tools.path(), "");
        rig.put("switch", first, "Game.ok\n");
        for part in &later {
            rig.put("switch", part, "binary part");
        }
        rig.put("switch", "Other.ok", "unrelated");

        let report = rig
            .go()
            .importing(&["switch"])
            .extractor(&seven.program)
            .run();

        let calls = fs::read_to_string(&seven.calls).expect("7z ran");
        assert_eq!(calls.lines().count(), 1, "{first}: {calls}");
        assert!(
            calls.trim_end().ends_with(first),
            "{first}: only the first part is opened: {calls}"
        );
        let mut expected: Vec<String> = later.iter().map(|part| (*part).to_owned()).collect();
        expected.extend([first.to_owned(), "Other.ok".to_owned()]);
        expected.sort();
        assert_eq!(rig.trashed(), expected, "{first}");
        assert!(report.failed.is_empty(), "{first}: {report:?}");
    }
}

#[test]
fn a_later_part_is_never_opened_on_its_own() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    for name in ["Game.part2.rar", "Game.r00", "Other.002", "Game.7z.002"] {
        rig.put("switch", name, "Game.ok\n");
    }

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    let report = go.run();

    assert!(!seven.calls.exists(), "7z was never run");
    assert!(go.seen.borrow().is_empty());
    assert_eq!(rig.names("Downloads/switch").len(), 4);
    assert!(report.failed.is_empty(), "{report:?}");
}

#[test]
fn extraction_waits_until_every_part_is_settled() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Game.part1.rar", "Game.ok\n");
    rig.put_aged("switch", "Game.part2.rar", "x", 10 * SECOND);

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    go.run();

    assert_eq!(go.seen.borrow().len(), 1);
    assert_eq!(
        go.seen.borrow()[0].2,
        15 * SECOND,
        "not while the second part was still being written"
    );
}

#[test]
fn a_part_still_downloading_keeps_the_whole_archive_untouched() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Game.part1.rar", "Game.ok\n");
    rig.put_aged("switch", "Game.part2.rar", "x", Duration::from_secs(7200));
    rig.put_aged(
        "switch",
        "Game.part3.rar.part",
        "x",
        Duration::from_secs(7200),
    );
    rig.put_aged(
        "switch",
        "Game.part3.rar.aria2",
        "x",
        Duration::from_secs(7200),
    );
    rig.put_aged("switch", "Game.part3.rar", "x", Duration::from_secs(7200));

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    go.run();

    // Part 3 has its download control file beside it: it is not settled, so the set waits.
    assert!(!seven.calls.exists(), "7z was not run");
    assert_eq!(rig.names("Downloads/switch").len(), 5);
}

#[test]
fn a_later_part_still_downloading_under_its_partial_name_keeps_the_set_untouched() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Game.7z.001", "Game.ok\n");
    rig.put_aged(
        "switch",
        "Game.7z.002.crdownload",
        "x",
        Duration::from_secs(7200),
    );

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    go.run();

    assert!(!seven.calls.exists(), "7z was not run");
    assert_eq!(
        rig.names("Downloads/switch"),
        ["Game.7z.001", "Game.7z.002.crdownload"]
    );
}

#[test]
fn a_truncated_archive_fails_with_7zs_last_line_and_takes_every_part_to_the_failed_folder() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Game.part1.rar", "TRUNCATED\n");
    rig.put("switch", "Game.part2.rar", "x");

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    let report = go.run();

    assert_eq!(rig.failed("switch"), ["Game.part1.rar", "Game.part2.rar"]);
    assert!(
        rig.names("Downloads/switch").is_empty(),
        "scratch removed too"
    );
    assert_eq!(report.failed.len(), 1, "one failure for the archive");
    assert_eq!(report.failed[0].name, "Game.part1.rar");
    assert_eq!(
        report.failed[0].reason,
        "extraction failed: Unexpected end of archive"
    );
    assert!(go.seen.borrow().is_empty(), "the importer was not asked");
    assert!(rig.trashed().is_empty());
    assert!(
        rig.log()
            .contains("fail  Game.part2.rar: a volume of Game.part1.rar, which failed"),
        "{}",
        rig.log()
    );
    let notes = go.notes.as_ref().expect("notes").0.borrow();
    assert!(
        notes[0].2.contains("Unexpected end of archive"),
        "{}",
        notes[0].2
    );
}

#[test]
fn an_archive_with_nothing_usable_in_it_goes_to_the_failed_folder_with_its_parts() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Pics.7z.001", "photo.jpg\nnotes.txt\n");
    rig.put("switch", "Pics.7z.002", "x");

    let report = rig
        .go()
        .importing(&["switch"])
        .extractor(&seven.program)
        .run();

    assert_eq!(rig.failed("switch"), ["Pics.7z.001", "Pics.7z.002"]);
    assert_eq!(
        report.failed[0].reason,
        "archive contained no recognised game files"
    );
    assert!(rig.trashed().is_empty());
    assert!(rig.names("Downloads/switch").is_empty());
}

#[test]
fn without_7z_an_archive_fails_naming_7z_with_no_link_and_loose_files_still_import() {
    let rig = Rig::new();
    rig.put("switch", "Pack.zip", "Game.ok\n");
    rig.put("switch", "Loose.ok", "x");

    let report = rig.go().importing(&["switch"]).run();

    assert_eq!(rig.failed("switch"), ["Pack.zip"]);
    let reason = &report.failed[0].reason;
    assert!(reason.contains("7z"), "{reason}");
    assert!(
        !reason.contains("http") && !reason.contains("://"),
        "{reason}"
    );
    assert_eq!(report.done, ["imported Loose.ok"]);
    assert!(!text(&report).contains("http"));
}

#[test]
fn a_scratch_folder_a_killed_run_left_is_removed_by_the_next() {
    let rig = Rig::new();
    let stale = rig.watch("switch").join(".emukeep-import-abc123");
    fs::create_dir_all(stale.join("half")).expect("scratch");
    fs::write(stale.join("half/file"), "x").expect("file");
    changed_at(&stale, start() - Duration::from_secs(7200));
    let other = rig.watch("switch").join(".emukeep-keep-me");
    fs::create_dir_all(&other).expect("a hidden folder of the user's");

    rig.go().importing(&["switch"]).run();

    assert_eq!(rig.names("Downloads/switch"), [".emukeep-keep-me"]);
}

#[test]
fn a_7z_that_never_finishes_is_stopped_at_its_cap_and_the_archive_fails() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "exec /bin/sleep 30");
    rig.put("switch", "Slow.zip", "Game.ok\n");
    let limits = emukeep_core::import::pass::Limits {
        extraction: Duration::from_millis(300),
        ..Default::default()
    };
    let began = std::time::Instant::now();

    let report = rig
        .go()
        .importing(&["switch"])
        .extractor(&seven.program)
        .limits(limits)
        .run();

    assert!(
        began.elapsed() < Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(rig.failed("switch"), ["Slow.zip"]);
    assert!(
        report.failed[0].reason.contains("7z did not finish"),
        "{report:?}"
    );
    assert!(rig.names("Downloads/switch").is_empty(), "scratch removed");
}

#[test]
fn an_archive_whose_every_find_failed_goes_to_the_failed_folder_whole_and_nothing_is_trashed() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Game.part1.rar", "Game.bad\n");
    rig.put("switch", "Game.part2.rar", "x");

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    let report = go.run();

    assert_eq!(rig.failed("switch"), ["Game.part1.rar", "Game.part2.rar"]);
    assert!(rig.trashed().is_empty(), "{:?}", rig.trashed());
    assert!(rig.names("Downloads/switch").is_empty());
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].reason, "Game.bad is broken");
}

#[test]
fn an_archive_with_one_find_imported_and_one_failed_sends_the_failed_one_and_trashes_the_archive() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("tools");
    let seven = fake_7z(tools.path(), "");
    rig.put("switch", "Pack.zip", "Game.ok\nUpdate.bad\n");

    let go = rig.go().importing(&["switch"]).extractor(&seven.program);
    let report = go.run();

    assert_eq!(rig.failed("switch"), ["Update.bad"]);
    assert_eq!(rig.trashed(), ["Pack.zip"]);
    assert_eq!(report.done, ["imported Game.ok"]);
}
