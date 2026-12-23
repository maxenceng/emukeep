//! launch.log: where it is, what a line looks like, the 1 MiB cap and an unwritable log.

use std::fs;
use std::path::Path;

use emukeep_core::launch::{CAP, Level, Log, log_path};

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
    move |name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).into())
    }
}

const NOON: u64 = 1_800_000_000;

fn log_at(path: &Path) -> Log {
    Log::at(path, || NOON)
}

#[test]
fn the_log_is_under_xdg_state_home() {
    let path = log_path(&env(&[("XDG_STATE_HOME", "/state")]), Path::new("/home/u"));

    assert_eq!(path, Path::new("/state/emukeep/launch.log"));
}

#[test]
fn without_a_state_home_it_is_under_the_homes_local_state() {
    let empty = log_path(&env(&[("XDG_STATE_HOME", "")]), Path::new("/home/u"));
    let relative = log_path(&env(&[("XDG_STATE_HOME", "state")]), Path::new("/home/u"));
    let unset = log_path(&env(&[]), Path::new("/home/u"));

    for path in [empty, relative, unset] {
        assert_eq!(path, Path::new("/home/u/.local/state/emukeep/launch.log"));
    }
}

#[test]
fn a_launch_appends_its_lines_with_the_time_and_level() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("emukeep/launch.log");
    let mut log = log_at(&path);
    log.note(Level::Step, "launch cemu");
    log.note(Level::Warning, "AutoMap is on");
    log.note(Level::Failure, "apply failed");
    log.flush();
    let mut again = log_at(&path);
    again.note(Level::Step, "launch eden");
    again.flush();

    let text = fs::read_to_string(&path).expect("the log is there");

    assert_eq!(
        text,
        "2027-01-15T08:00:00Z step     launch cemu\n\
         2027-01-15T08:00:00Z warning  AutoMap is on\n\
         2027-01-15T08:00:00Z failure  apply failed\n\
         2027-01-15T08:00:00Z step     launch eden\n"
    );
}

#[test]
fn a_message_of_several_lines_is_one_line_each_so_the_cap_drops_whole_lines() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    let mut log = log_at(&path);
    log.note(Level::Failure, "first\n\n  \nsecond");
    log.flush();

    let text = fs::read_to_string(&path).expect("the log is there");

    assert_eq!(
        text.lines().count(),
        2,
        "a blank line is not logged: {text}"
    );
    assert!(text.lines().all(|line| line.starts_with("2027-")), "{text}");
}

#[test]
fn the_cap_is_one_mebibyte() {
    assert_eq!(CAP, 1024 * 1024);
}

fn filled(path: &Path, bytes: usize) {
    // Lines of 100 bytes with their newline, numbered, so which survive can be told.
    let mut text = String::new();
    let mut number = 0;
    while text.len() < bytes {
        text.push_str(&format!("{number:0>8} {}\n", "x".repeat(90)));
        number += 1;
    }
    assert_eq!(text.len(), bytes, "bytes is a multiple of the line");
    fs::write(path, text).expect("write an old log");
}

#[test]
fn a_log_that_ends_under_the_cap_keeps_every_line() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    // 104_800 whole lines of 100 bytes are 10_480_000: far over. Keep to whole lines under the cap.
    filled(&path, 100 * 10_000);
    let before = fs::read_to_string(&path).expect("read");
    let mut log = log_at(&path);
    log.note(Level::Step, "one more");
    log.flush();

    let after = fs::read_to_string(&path).expect("read");

    assert!(after.starts_with(&before));
    assert!(after.len() < CAP);
}

#[test]
fn a_log_that_would_reach_the_cap_loses_its_oldest_lines_until_it_is_under() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    filled(&path, 1_048_500);
    let mut log = log_at(&path);
    log.note(Level::Step, &format!("the newest line {}", "n".repeat(80)));
    log.flush();

    let after = fs::read_to_string(&path).expect("read");

    assert!(after.len() < CAP, "{}", after.len());
    assert!(after.contains("the newest line "));
    assert!(
        !after.starts_with("00000000 "),
        "the oldest line is the one dropped"
    );
    assert!(after.lines().next().expect("a line").starts_with("0000"));
}

#[test]
fn a_log_exactly_one_byte_under_the_cap_is_left_alone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    let line = "2027-01-15T08:00:00Z step     ";
    let newest = format!("{line}x\n");
    let old = CAP - 1 - newest.len();
    fs::write(&path, "a".repeat(old - 1) + "\n").expect("write");
    let mut log = log_at(&path);
    log.note(Level::Step, "x");
    log.flush();

    let after = fs::read_to_string(&path).expect("read");

    assert_eq!(after.len(), CAP - 1);
    assert!(after.starts_with('a'));
}

#[test]
fn a_log_exactly_at_the_cap_is_trimmed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    let newest = "2027-01-15T08:00:00Z step     x\n";
    let old = CAP - newest.len();
    fs::write(&path, "a".repeat(old - 1) + "\n").expect("write");
    let mut log = log_at(&path);
    log.note(Level::Step, "x");
    log.flush();

    let after = fs::read_to_string(&path).expect("read");

    assert_eq!(after, newest, "the one old line was dropped to get under");
}

#[test]
fn an_unwritable_log_is_reported_and_never_panics() {
    let dir = tempfile::tempdir().expect("temp dir");
    // A file where the folder should be.
    let blocker = dir.path().join("emukeep");
    fs::write(&blocker, "not a folder").expect("write a file");
    let mut log = log_at(&blocker.join("launch.log"));
    log.note(Level::Step, "launch cemu");

    let problem = log.flush();

    assert!(problem.is_some());
}
