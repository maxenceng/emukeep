//! The real notifier, against a script that stands in for `notify-send`: what it is run with, and
//! that a missing program is never an error of the run.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::notify::{Notify as _, SystemNotifier, Urgency};

/// An executable script; commands inside it are called by absolute path.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    emukeep_testkit::write_executable(&path, format!("#!/bin/sh\n{body}\n"));
    path
}

#[test]
fn a_notification_is_sent_with_its_urgency_title_and_body() {
    let dir = tempfile::tempdir().expect("dir");
    let log = dir.path().join("log");
    let program = script(
        dir.path(),
        "notify-send",
        &format!(
            "for arg in \"$@\"; do printf '[%s]' \"$arg\" >> {}; done",
            log.display()
        ),
    );

    SystemNotifier::at(&program).notify(
        Urgency::Critical,
        "Emulator update had problems",
        "cemu: failed",
    );

    assert_eq!(
        fs::read_to_string(&log).expect("ran"),
        "[--app-name=emukeep][--icon=system-software-update][--urgency=critical]\
         [Emulator update had problems][cemu: failed]"
    );
}

#[test]
fn a_notification_can_name_its_own_app_and_icon() {
    let dir = tempfile::tempdir().expect("dir");
    let log = dir.path().join("log");
    let program = script(
        dir.path(),
        "notify-send",
        &format!(
            "for arg in \"$@\"; do printf '[%s]' \"$arg\" >> {}; done",
            log.display()
        ),
    );

    SystemNotifier::at(&program)
        .named("Emulation", "applications-games")
        .notify(Urgency::Normal, "Game import: 1 done", "body");

    assert_eq!(
        fs::read_to_string(&log).expect("ran"),
        "[--app-name=Emulation][--icon=applications-games][--urgency=normal]\
         [Game import: 1 done][body]"
    );
}

#[test]
fn a_missing_or_failing_notify_send_is_silent() {
    let dir = tempfile::tempdir().expect("dir");
    let failing = script(dir.path(), "notify-send", "exit 1");

    SystemNotifier::at(Path::new("/nonexistent/notify-send")).notify(Urgency::Normal, "t", "b");
    SystemNotifier::at(&failing).notify(Urgency::Normal, "t", "b");
}

#[test]
fn a_notify_send_that_hangs_is_given_up_on() {
    let dir = tempfile::tempdir().expect("dir");
    let hangs = script(dir.path(), "notify-send", "exec /bin/sleep 30");
    let began = std::time::Instant::now();

    SystemNotifier::at(&hangs)
        .waiting(std::time::Duration::from_millis(300))
        .notify(Urgency::Normal, "t", "b");

    assert!(
        began.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );
}
