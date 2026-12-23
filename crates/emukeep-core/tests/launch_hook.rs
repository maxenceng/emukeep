//! The pre-launch hook: its environment, its exit code, a program that cannot start and the
//! timeout. The hooks are small shell commands in a temp dir, never an emulator.

use std::fs;
use std::time::{Duration, Instant};

use emukeep_core::launch::{HOOK_TIMEOUT, HookEnd, Hooks, SystemHooks};

fn shell(script: &str) -> Vec<String> {
    ["sh", "-c", script].map(str::to_owned).to_vec()
}

#[test]
fn a_hook_may_run_for_thirty_seconds() {
    assert_eq!(HOOK_TIMEOUT, Duration::from_secs(30));
}

#[test]
fn a_hook_that_succeeds_ends_with_exit_code_zero() {
    let end = SystemHooks.run(&shell("exit 0"), &[], Duration::from_secs(5));

    assert_eq!(end, HookEnd::Exited(Some(0)));
}

#[test]
fn a_hook_that_fails_reports_its_exit_code() {
    let end = SystemHooks.run(&shell("exit 3"), &[], Duration::from_secs(5));

    assert_eq!(end, HookEnd::Exited(Some(3)));
}

#[test]
fn a_hook_is_given_the_environment_it_is_handed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let out = dir.path().join("seen");
    let script = format!(
        "printf '%s|%s' \"$EMUKEEP_ROM\" \"$EMUKEEP_EMULATOR\" > {}",
        out.display()
    );

    let end = SystemHooks.run(
        &shell(&script),
        &[
            ("EMUKEEP_ROM".to_owned(), "/roms/x.iso".to_owned()),
            ("EMUKEEP_EMULATOR".to_owned(), "dolphin".to_owned()),
        ],
        Duration::from_secs(5),
    );

    assert_eq!(end, HookEnd::Exited(Some(0)));
    assert_eq!(
        fs::read_to_string(out).expect("the hook wrote"),
        "/roms/x.iso|dolphin"
    );
}

#[test]
fn a_hook_that_cannot_start_says_why() {
    let end = SystemHooks.run(
        &["/path/to/missing-program".to_owned()],
        &[],
        Duration::from_secs(5),
    );

    let HookEnd::NotStarted(why) = end else {
        panic!("{end:?}");
    };
    assert!(why.contains("/path/to/missing-program"), "{why}");
}

#[test]
fn a_hook_still_running_at_its_timeout_is_stopped_with_what_it_started() {
    let dir = tempfile::tempdir().expect("temp dir");
    let marker = dir.path().join("late");
    // The shell starts a child that would write the marker after the timeout.
    let script = format!("(sleep 1; echo late > {}) & wait", marker.display());
    let started = Instant::now();

    let end = SystemHooks.run(&shell(&script), &[], Duration::from_millis(200));

    assert_eq!(end, HookEnd::TimedOut);
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "{:?}",
        started.elapsed()
    );
    std::thread::sleep(Duration::from_millis(1_300));
    assert!(!marker.exists(), "the hook's child was stopped too");
}

#[test]
fn a_hook_that_ends_just_before_its_timeout_is_not_timed_out() {
    let end = SystemHooks.run(&shell("sleep 0.1"), &[], Duration::from_millis(2_000));

    assert_eq!(end, HookEnd::Exited(Some(0)));
}

#[test]
fn a_hook_killed_by_a_signal_has_no_exit_code() {
    let end = SystemHooks.run(&shell("kill -9 $$"), &[], Duration::from_secs(5));

    assert_eq!(end, HookEnd::Exited(None));
}
