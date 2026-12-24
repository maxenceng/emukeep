//! The real notifier and polkit probe, against scripts that stand in for `notify-send` and
//! `pkcheck`: what each is run with, and that a missing program is never an error of the run.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use emukeep_core::update::{Notify as _, PolkitAnswer, SystemNotifier, Urgency, polkit_context};

/// A script written in one test while another starts a process can fail with "text file busy".
static TURN: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An executable script; commands inside it are called by absolute path.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

#[test]
fn a_notification_is_sent_with_its_urgency_title_and_body() {
    let _turn = one_at_a_time();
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
fn a_missing_or_failing_notify_send_is_silent() {
    let _turn = one_at_a_time();
    let dir = tempfile::tempdir().expect("dir");
    let failing = script(dir.path(), "notify-send", "exit 1");

    SystemNotifier::at(Path::new("/nonexistent/notify-send")).notify(Urgency::Normal, "t", "b");
    SystemNotifier::at(&failing).notify(Urgency::Normal, "t", "b");
}

#[test]
fn polkit_says_whether_a_system_flatpak_update_needs_no_prompt_here() {
    let _turn = one_at_a_time();
    let dir = tempfile::tempdir().expect("dir");
    let log = dir.path().join("log");
    let yes = script(
        dir.path(),
        "pkcheck-yes",
        &format!("printf '%s' \"$*\" > {}; exit 0", log.display()),
    );
    let challenge = script(
        dir.path(),
        "pkcheck-challenge",
        "echo 'polkit\\56challenge=true'; exit 2",
    );
    let no = script(dir.path(), "pkcheck-no", "exit 1");

    assert_eq!(polkit_context(&yes), Ok(PolkitAnswer::Authorised));
    let asked = fs::read_to_string(&log).expect("ran");
    assert!(
        asked.starts_with("--action-id org.freedesktop.Flatpak.app-update --process "),
        "{asked}"
    );
    assert!(
        asked.ends_with(&std::process::id().to_string()),
        "the process asked about is this one: {asked}"
    );
    assert_eq!(polkit_context(&challenge), Ok(PolkitAnswer::NeedsPassword));
    assert_eq!(polkit_context(&no), Ok(PolkitAnswer::Refused));
    let missing = polkit_context(Path::new("/nonexistent/pkcheck")).expect_err("no pkcheck");
    assert!(missing.contains("cannot be run"), "{missing}");
}

#[test]
fn a_notify_send_that_hangs_is_given_up_on() {
    let _turn = one_at_a_time();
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
