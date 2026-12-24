//! The schedule: a systemd user timer that starts `update --scheduled` daily, and a scheduled run
//! that acts only when the last good run is 7 or more days old. systemctl is a fake: nothing here
//! reaches a real systemd user directory.

use std::cell::RefCell;
use std::fs;
use std::path::Path;

use emukeep_core::systemd::{Answer, MARKER};
use emukeep_core::update::{Schedule, Store, install_timer};

const DAY: u64 = 86_400;
const NOW: u64 = 1_798_106_400;

#[test]
fn a_scheduled_run_is_due_with_no_good_run_and_seven_days_after_the_last() {
    let home = tempfile::tempdir().expect("home");
    let store = Store::at(home.path());
    let schedule = Schedule::of(&store);
    assert!(schedule.due(NOW), "never run");

    schedule.record_good(NOW).expect("recorded");

    assert!(!schedule.due(NOW + DAY));
    assert!(!schedule.due(NOW + 7 * DAY - 1), "the boundary is 7 days");
    assert!(schedule.due(NOW + 7 * DAY));
    assert_eq!(schedule.last_good(), Some(NOW));
}

#[test]
fn an_unreadable_stamp_is_due_rather_than_never() {
    let home = tempfile::tempdir().expect("home");
    let store = Store::at(home.path());
    fs::write(home.path().join("last-good-run"), "yesterday").expect("stamp");

    assert!(Schedule::of(&store).due(NOW));
}

#[test]
fn the_timer_starts_the_scheduled_update_daily_and_is_enabled() {
    let units = tempfile::tempdir().expect("units");
    let ran: RefCell<Vec<String>> = RefCell::default();
    let systemctl = |args: &[&str]| {
        ran.borrow_mut().push(args.join(" "));
        Ok(Answer {
            success: true,
            text: String::new(),
        })
    };

    let done = install_timer(units.path(), Path::new("/opt/emukeep/emukeep"), &systemctl)
        .expect("installed");

    let service = fs::read_to_string(units.path().join("emukeep-update.service")).expect("service");
    let timer = fs::read_to_string(units.path().join("emukeep-update.timer")).expect("timer");
    assert!(
        service.contains("ExecStart=\"/opt/emukeep/emukeep\" update --scheduled"),
        "{service}"
    );
    assert!(service.starts_with(MARKER), "{service}");
    assert!(service.contains("Type=oneshot"), "{service}");
    assert!(timer.contains("OnCalendar=daily"), "{timer}");
    assert!(timer.contains("Persistent=true"), "{timer}");
    assert!(timer.contains("WantedBy=timers.target"), "{timer}");
    assert_eq!(
        *ran.borrow(),
        [
            "--user daemon-reload",
            "--user enable --now emukeep-update.timer"
        ]
    );
    assert!(done.contains("emukeep-update.timer"), "{done}");
}

#[test]
fn a_systemctl_that_fails_is_the_error() {
    let units = tempfile::tempdir().expect("units");
    let systemctl = |_: &[&str]| {
        Ok(Answer {
            success: false,
            text: "Failed to connect to bus".to_owned(),
        })
    };

    let why = install_timer(units.path(), Path::new("/usr/bin/emukeep"), &systemctl)
        .expect_err("refused");

    assert!(why.contains("Failed to connect to bus"), "{why}");
}

#[test]
fn a_timer_someone_else_wrote_is_left_as_it_is() {
    let units = tempfile::tempdir().expect("units");
    let theirs = units.path().join("emukeep-update.timer");
    fs::write(&theirs, "[Timer]\nOnCalendar=hourly\n").expect("their timer");
    let systemctl = |_: &[&str]| -> Result<Answer, String> { panic!("systemctl must not run") };

    let why = install_timer(units.path(), Path::new("/usr/bin/emukeep"), &systemctl)
        .expect_err("refused");

    assert!(why.contains("was not written by emukeep"), "{why}");
    assert_eq!(
        fs::read_to_string(&theirs).expect("timer"),
        "[Timer]\nOnCalendar=hourly\n"
    );
    assert!(
        !units.path().join("emukeep-update.service").exists(),
        "the service beside it is not written either"
    );
}
