//! The systemd user units emukeep writes: what a unit file holds, that a unit emukeep did not write
//! is never touched, and what `systemctl` is asked. `systemctl` is a fake or a script: nothing here
//! reaches a real systemd.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use emukeep_core::systemd::{
    Answer, MARKER, SystemSystemctl, enable_now, is_enabled, path_text, write_unit,
};

/// A script; commands inside it are called by absolute path.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    emukeep_testkit::write_executable(&path, format!("#!/bin/sh\n{body}\n"));
    path
}

fn answer(success: bool, text: &str) -> Result<Answer, String> {
    Ok(Answer {
        success,
        text: text.to_owned(),
    })
}

#[test]
fn a_unit_is_written_with_the_mark_that_says_emukeep_wrote_it() {
    let units = tempfile::tempdir().expect("units");

    write_unit(units.path(), "emukeep-x.path", "[Path]\nPathChanged=/a\n").expect("written");

    let text = fs::read_to_string(units.path().join("emukeep-x.path")).expect("unit");
    assert_eq!(text, format!("{MARKER}\n[Path]\nPathChanged=/a\n"));
}

#[test]
fn a_unit_emukeep_wrote_is_replaced_and_one_it_did_not_is_left_as_it_is() {
    let units = tempfile::tempdir().expect("units");
    write_unit(units.path(), "emukeep-x.timer", "[Timer]\nOnBootSec=1\n").expect("first");
    write_unit(units.path(), "emukeep-x.timer", "[Timer]\nOnBootSec=2\n").expect("replaced");
    assert!(
        fs::read_to_string(units.path().join("emukeep-x.timer"))
            .expect("unit")
            .contains("OnBootSec=2")
    );
    let theirs = units.path().join("emukeep-y.timer");
    fs::write(&theirs, "[Timer]\nOnBootSec=99\n").expect("a unit someone else wrote");

    let why = write_unit(units.path(), "emukeep-y.timer", "[Timer]\n").expect_err("refused");

    assert!(why.contains("emukeep-y.timer"), "{why}");
    assert!(why.contains("not written by emukeep"), "{why}");
    assert_eq!(
        fs::read_to_string(&theirs).expect("unit"),
        "[Timer]\nOnBootSec=99\n"
    );
}

#[test]
fn enabling_reloads_the_manager_then_enables_each_unit_now() {
    let ran: RefCell<Vec<String>> = RefCell::default();
    let systemctl = |args: &[&str]| {
        ran.borrow_mut().push(args.join(" "));
        answer(true, "")
    };

    enable_now(&systemctl, &["a.path", "a.timer"]).expect("enabled");

    assert_eq!(
        *ran.borrow(),
        [
            "--user daemon-reload",
            "--user enable --now a.path",
            "--user enable --now a.timer"
        ]
    );
}

#[test]
fn a_systemctl_that_fails_is_the_error_with_what_it_said() {
    let systemctl = |_: &[&str]| answer(false, "Failed to connect to bus");

    let why = enable_now(&systemctl, &["a.timer"]).expect_err("refused");

    assert!(
        why.contains("systemctl --user daemon-reload failed"),
        "{why}"
    );
    assert!(why.contains("Failed to connect to bus"), "{why}");
}

#[test]
fn a_unit_is_enabled_when_systemctl_says_so_and_a_systemctl_that_cannot_run_is_an_error() {
    let enabled = |args: &[&str]| {
        assert_eq!(args, ["--user", "is-enabled", "emu-import.path"]);
        answer(true, "enabled")
    };
    let disabled = |_: &[&str]| answer(false, "disabled");
    let broken = |_: &[&str]| Err("systemctl cannot be run: no such file".to_owned());

    assert_eq!(is_enabled(&enabled, "emu-import.path"), Ok(true));
    assert_eq!(is_enabled(&disabled, "emu-import.path"), Ok(false));
    assert!(is_enabled(&broken, "emu-import.path").is_err());
}

#[test]
fn the_real_systemctl_answers_with_its_exit_and_its_words() {
    let dir = tempfile::tempdir().expect("dir");
    let fake = script(
        dir.path(),
        "systemctl",
        "if [ \"$1\" = ok ]; then echo fine; exit 0; fi\necho 'it broke' >&2\nexit 1",
    );
    let systemctl = SystemSystemctl::at(&fake);

    let good = systemctl.run(&["ok"]).expect("ran");
    let bad = systemctl.run(&["no"]).expect("ran");

    assert!(good.success);
    assert_eq!(good.text, "fine");
    assert!(!bad.success);
    assert_eq!(bad.text, "it broke");
    let missing = SystemSystemctl::at(Path::new("/nonexistent/systemctl"))
        .run(&["x"])
        .expect_err("no systemctl");
    assert!(missing.contains("cannot be run"), "{missing}");
}

#[test]
fn a_systemctl_that_leaves_something_holding_its_output_is_given_up_on() {
    let dir = tempfile::tempdir().expect("dir");
    let holds = script(dir.path(), "systemctl", "/bin/sleep 5 &");
    let began = Instant::now();

    let why = SystemSystemctl::at(&holds)
        .waiting(Duration::from_millis(300))
        .run(&["enable"])
        .expect_err("given up");

    assert!(why.contains("did not answer"), "{why}");
    assert!(
        began.elapsed() < Duration::from_secs(4),
        "{:?}",
        began.elapsed()
    );
}

#[test]
fn a_systemctl_that_hangs_is_given_up_on() {
    let dir = tempfile::tempdir().expect("dir");
    let hangs = script(dir.path(), "systemctl", "exec /bin/sleep 30");
    let began = Instant::now();

    let why = SystemSystemctl::at(&hangs)
        .waiting(Duration::from_millis(300))
        .run(&["enable"])
        .expect_err("given up");

    assert!(why.contains("did not answer"), "{why}");
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );
}

#[test]
fn a_path_a_unit_file_would_cut_or_continue_is_refused() {
    assert_eq!(
        path_text(Path::new("/home/u/Downloads/My Switch")).expect("plain"),
        "/home/u/Downloads/My Switch"
    );
    for refused in [
        "/home/u/Downloads/switch ",
        "/home/u/Downloads/switch\t",
        "/home/u/Downloads/switch\\",
        "/home/u/Downloads/50%",
        "/home/u/Down\nloads",
    ] {
        assert!(path_text(Path::new(refused)).is_err(), "{refused:?}");
    }
}
