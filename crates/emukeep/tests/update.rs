//! `emukeep update` and `emukeep rollback` run as a binary on a temp home, with no network: what
//! is left alone and listed, what refuses and changes nothing, the timer it installs through a
//! stand-in `systemctl`, and a scheduled run that waits for its week.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const GENERIC: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n\
                       [process]\nname = \"emukeep-absent\"\n\
                       [\"config.yml\".Video]\nScale = 200\n";

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

fn generic_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    write(
        home.path(),
        ".config/demo/config.yml",
        "Video:\n  Scale: 100\n",
    );
    write(home.path(), ".config/emukeep/emulators/demo.toml", GENERIC);
    fs::create_dir_all(home.path().join("usr/bin")).expect("bin");
    home
}

fn emukeep(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("usr/bin"))
        .args(args)
        .output()
        .expect("run emukeep")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_generic_target_is_listed_as_not_updated_and_the_run_is_good() {
    let home = generic_home();

    let output = emukeep(home.path(), &["update"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}{}",
        stdout(&output),
        stderr(&output)
    );
    assert!(
        stdout(&output).contains("demo: not updated by emukeep"),
        "{}",
        stdout(&output)
    );
    assert!(
        home.path()
            .join(".local/state/emukeep/last-good-run")
            .is_file(),
        "a good run is recorded for the schedule"
    );
    assert_eq!(
        fs::read_to_string(home.path().join(".config/demo/config.yml")).expect("config"),
        "Video:\n  Scale: 100\n",
        "nothing is applied to a target that is not updated"
    );
}

#[test]
fn rollback_with_nothing_kept_refuses_and_changes_nothing() {
    let home = generic_home();
    write(home.path(), ".config/emukeep/emulators/cemu.toml", "");

    let output = emukeep(home.path(), &["rollback", "cemu"]);

    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(
        stderr(&output).contains("no previous build of cemu"),
        "{}",
        stderr(&output)
    );
    assert!(!home.path().join(".local/state/emukeep").exists());
}

#[test]
fn the_timer_is_installed_in_the_user_units_and_enabled() {
    let home = generic_home();
    let log = home.path().join("systemctl.log");
    let systemctl = home.path().join("usr/bin/systemctl");
    fs::create_dir_all(systemctl.parent().expect("a parent")).expect("create dirs");
    emukeep_testkit::write_executable(
        &systemctl,
        format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\n", log.display()),
    );

    let output = emukeep(home.path(), &["update", "--install-timer"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}{}",
        stdout(&output),
        stderr(&output)
    );
    let service = fs::read_to_string(
        home.path()
            .join(".config/systemd/user/emukeep-update.service"),
    )
    .expect("service");
    assert!(service.contains("update --scheduled"), "{service}");
    assert!(
        home.path()
            .join(".config/systemd/user/emukeep-update.timer")
            .is_file()
    );
    assert_eq!(
        fs::read_to_string(&log).expect("systemctl ran"),
        "--user daemon-reload\n--user enable --now emukeep-update.timer\n"
    );
}

#[test]
fn a_scheduled_run_within_the_week_does_nothing() {
    let home = generic_home();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_secs();
    write(
        home.path(),
        ".local/state/emukeep/last-good-run",
        &format!("{}\n", now - 86_400),
    );

    let output = emukeep(home.path(), &["update", "--scheduled"]);

    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("1 day ago"), "{}", stdout(&output));
    assert!(!stdout(&output).contains("demo:"), "{}", stdout(&output));
}

#[test]
fn an_emulator_never_run_is_left_alone_until_apply_has_run() {
    let home = tempfile::tempdir().expect("temp dir");
    let image = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../emukeep-core/tests/fixtures/homes/cemu-never-run/home/Applications");
    fs::create_dir_all(home.path().join("Applications")).expect("create dirs");
    for file in fs::read_dir(image).expect("the fixture") {
        let file = file.expect("a file");
        fs::copy(
            file.path(),
            home.path().join("Applications").join(file.file_name()),
        )
        .expect("copy the AppImage");
    }
    write(
        home.path(),
        ".config/emukeep/emulators/cemu.toml",
        "[\"settings.xml\".content]\nfullscreen = true\n",
    );

    for flags in [
        &["update", "cemu"][..],
        &["update", "cemu", "--accept-inconclusive"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_emukeep"))
            .env_clear()
            .env("HOME", home.path())
            .env("PATH", home.path().join("usr/bin"))
            // Nothing listens there, so no test asks the real network.
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .args(flags)
            .output()
            .expect("run emukeep");

        let said = stdout(&output);
        assert_eq!(output.status.code(), Some(0), "{said}{}", stderr(&output));
        assert!(said.contains("cemu: not updated by emukeep"), "{said}");
        assert!(said.contains("run `emukeep apply cemu` first"), "{said}");
        assert!(!home.path().join(".config/Cemu").exists());
    }
}
