//! Signals caught for a while: a signal is only a flag while it is caught, and ends the process
//! again afterwards. Each case runs in a child of its own, as it signals itself.

use std::os::unix::process::ExitStatusExt as _;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use emukeep_core::update::{Passing, hand_back_signals};

const CASE: &str = "EMUKEEP_SIGNAL_CASE";
const SIGINT: i32 = 2;

const SIGHUP: i32 = 1;

fn raise() {
    send(rustix::process::Signal::INT);
}

fn send(signal: rustix::process::Signal) {
    rustix::process::kill_process(rustix::process::getpid(), signal).expect("signal itself");
    std::thread::sleep(Duration::from_millis(300));
}

/// Runs the case `name` of this file in a child and returns how it ended.
fn child(name: &str) -> std::process::ExitStatus {
    child_with("--default-signal=HUP", name)
}

/// The same with SIGHUP set as `hangup` says, whatever the test run was started with.
fn child_with(hangup: &str, name: &str) -> std::process::ExitStatus {
    Command::new("env")
        .arg(hangup)
        .arg(std::env::current_exe().expect("this test binary"))
        .args(["--exact", "the_case_run_in_a_child", "--nocapture"])
        .env(CASE, name)
        .status()
        .expect("run the child")
}

#[test]
fn the_case_run_in_a_child() {
    let Ok(case) = std::env::var(CASE) else {
        return;
    };
    match case.as_str() {
        "caught" => {
            let passing = Passing::catch().expect("caught");
            assert!(!passing.came());
            raise();
            assert!(passing.came());
        }
        "released" => {
            drop(Passing::catch().expect("caught"));
            raise();
        }
        "caught again" => {
            drop(Passing::catch().expect("caught"));
            let passing = Passing::catch().expect("caught");
            assert!(!passing.came(), "an earlier catch is forgotten");
            raise();
            assert!(passing.came());
        }
        "handed back" => {
            drop(Passing::catch().expect("caught"));
            hand_back_signals();
            let forwarded = Arc::new(AtomicBool::new(false));
            signal_hook::flag::register(SIGINT, Arc::clone(&forwarded)).expect("registered");
            raise();
            assert!(forwarded.load(Ordering::Relaxed));
        }
        "hung up" => {
            let passing = Passing::catch().expect("caught");
            send(rustix::process::Signal::HUP);
            assert!(passing.came());
        }
        "hung up later" => {
            drop(Passing::catch().expect("caught"));
            hand_back_signals();
            send(rustix::process::Signal::HUP);
        }
        "outlives its terminal" => {
            let passing = Passing::catch().expect("caught");
            send(rustix::process::Signal::HUP);
            assert!(!passing.came());
        }
        other => panic!("no case {other}"),
    }
}

#[test]
fn a_signal_is_a_flag_while_it_is_caught() {
    assert!(child("caught").success());
    assert!(child("caught again").success());
}

#[test]
fn a_signal_ends_the_process_again_once_the_catching_ends() {
    assert_eq!(child("released").signal(), Some(SIGINT));
}

#[test]
fn a_later_handler_has_the_signal_to_itself_once_it_is_handed_back() {
    assert!(child("handed back").success());
}

#[test]
fn a_closed_terminal_is_a_stop_while_caught_and_ends_the_process_afterwards() {
    assert!(child("hung up").success());
    assert_eq!(child("hung up later").signal(), Some(SIGHUP));
}

#[test]
fn a_hangup_the_process_was_started_to_ignore_stays_ignored() {
    assert!(child_with("--ignore-signal=HUP", "outlives its terminal").success());
}
