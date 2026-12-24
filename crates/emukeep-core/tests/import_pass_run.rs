//! What every import run does around its items: the lock, the notification, the log, what a manual
//! run prints and what exit it asks for.

mod support;

use emukeep_core::import::pass::{Lock, text};
use emukeep_core::notify::Urgency;
use support::pass::Rig;

#[test]
fn a_run_while_another_import_holds_the_lock_does_nothing_and_says_so() {
    let rig = Rig::new();
    rig.put("switch", "Game.ok", "x");
    let held = Lock::try_acquire(&rig.state().join("import.lock"))
        .expect("no error")
        .expect("the lock is free");

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert!(report.busy);
    assert!(report.succeeded(), "another import running is no failure");
    assert_eq!(text(&report), "another import is running\n");
    assert_eq!(rig.names("Downloads/switch"), ["Game.ok"]);
    assert!(go.seen.borrow().is_empty());
    assert!(go.notes.as_ref().expect("notes").0.borrow().is_empty());
    drop(held);
    assert_eq!(
        rig.go().importing(&["switch"]).run().done.len(),
        1,
        "free again"
    );
}

#[test]
fn one_notification_sums_the_run_up_with_every_item_and_what_to_do_next() {
    let rig = Rig::new();
    rig.put("switch", "A.ok", "x");
    rig.put("switch", "B.dup", "x");
    rig.put("switch", "C.bad", "x");

    let go = rig.go().importing(&["switch"]);
    go.run();

    let notes = go.notes.as_ref().expect("notes").0.borrow();
    assert_eq!(notes.len(), 1, "one notification for the run");
    let (urgency, title, body) = &notes[0];
    assert_eq!(*urgency, Urgency::Normal);
    assert_eq!(title, "Game import: 2 done, 1 failed");
    assert_eq!(
        body,
        "\u{2714} imported A.ok\n\u{2714} B.dup (already in library)\n\u{2718} C.bad: C.bad is broken\n\nRestart ES-DE (or Rescan its library) to see new games."
    );
}

#[test]
fn a_run_that_only_failed_says_how_many_failed_and_no_restart() {
    let rig = Rig::new();
    rig.put("switch", "C.bad", "x");

    let go = rig.go().importing(&["switch"]);
    go.run();

    let notes = go.notes.as_ref().expect("notes").0.borrow();
    assert_eq!(notes[0].1, "Game import: 0 done, 1 failed");
    assert!(!notes[0].2.contains("Restart ES-DE"), "{}", notes[0].2);
}

#[test]
fn nothing_is_sent_when_nothing_happened() {
    let rig = Rig::new();
    std::fs::create_dir_all(rig.watch("switch")).expect("watch folder");

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert!(go.notes.as_ref().expect("notes").0.borrow().is_empty());
    assert_eq!(
        text(&report),
        "ps3: not supported yet, its folder is left as it is\n\
         ps4: not supported yet, its folder is left as it is\n\
         wiiu: not supported yet, its folder is left as it is\n\
         nothing to import\n"
    );
    assert_eq!(rig.log(), "", "nothing happened, nothing is logged");
}

#[test]
fn a_notification_is_cut_to_fit() {
    let rig = Rig::new();
    for n in 0..80 {
        rig.put(
            "switch",
            &format!("A very long name of a game number {n:03} in the pile.ok"),
            "x",
        );
    }

    let go = rig.go().importing(&["switch"]);
    go.run();

    let notes = go.notes.as_ref().expect("notes").0.borrow();
    assert_eq!(notes[0].1, "Game import: 80 done");
    assert_eq!(notes[0].2.chars().count(), 1500);
}

#[test]
fn without_notify_send_the_run_says_so_in_the_log_and_still_imports() {
    let rig = Rig::new();
    rig.put("switch", "A.ok", "x");

    let report = rig.go().importing(&["switch"]).without_notify_send().run();

    assert_eq!(report.done.len(), 1, "imported all the same");
    assert!(rig.names("Downloads/switch").is_empty());
    assert!(
        rig.log()
            .contains("warn  notify-send is not installed: no notification was sent"),
        "{}",
        rig.log()
    );
    assert!(report.succeeded());
}

#[test]
fn an_item_that_fails_still_succeeds_and_the_report_lists_it() {
    let rig = Rig::new();
    rig.put("switch", "C.bad", "x");

    let report = rig.go().importing(&["switch"]).run();

    assert!(
        report.succeeded(),
        "reported and recoverable from the failed folder"
    );
    assert_eq!(
        text(&report).lines().next(),
        Some("failed   C.bad: C.bad is broken")
    );
}

#[test]
fn a_log_that_cannot_be_written_is_a_warning_and_the_run_goes_on() {
    let rig = Rig::new();
    rig.put("switch", "A.ok", "x");
    // A folder where the log file should be.
    std::fs::create_dir_all(rig.state().join("import.log")).expect("a folder in the way");

    let report = rig.go().importing(&["switch"]).run();

    assert_eq!(report.done.len(), 1);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("import.log cannot be written")),
        "{report:?}"
    );
}
