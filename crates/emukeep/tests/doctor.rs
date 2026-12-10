//! `emukeep doctor` run as a binary on a temp home: a clean environment, never the real one.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const GENERIC: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n\
                       [process]\nname = \"emukeep-absent\"\n";

/// A home with a `demo` generic target whose config is there.
fn home_with_intent() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    write(
        home.path(),
        ".config/demo/config.yml",
        "Video:\n  Scale: 100\n",
    );
    write(home.path(), ".config/emukeep/emulators/demo.toml", GENERIC);
    home
}

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

fn doctor(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .arg("doctor")
        .args(args)
        .output()
        .expect("run emukeep")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_ready_machine_prints_the_report_and_exits_zero() {
    let home = home_with_intent();

    let output = doctor(home.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(text.starts_with("intent\n"), "{text}");
    assert!(text.contains("\napply / prune\n"), "{text}");
    assert!(text.contains("\nlaunch\n"), "{text}");
    assert!(text.contains("\npads\n"), "{text}");
    assert!(
        text.contains("  ready    install of demo: declared, version unknown\n"),
        "{text}"
    );
    assert!(text.contains("\nimport\n  not used\n"), "{text}");
    assert!(text.ends_with("\nready\n"), "{text}");
}

#[test]
fn no_intent_dir_exits_one() {
    let home = tempfile::tempdir().expect("temp dir");

    let output = doctor(home.path(), &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("missing  intent dir: the intent dir"));
}

#[test]
fn json_prints_the_same_report_with_the_same_exit_codes() {
    let ready = home_with_intent();
    let empty = tempfile::tempdir().expect("temp dir");

    let ok = doctor(ready.path(), &["--json"]);
    let failed = doctor(empty.path(), &["--json"]);

    assert_eq!(ok.status.code(), Some(0));
    assert!(stdout(&ok).starts_with(r#"{"schema_version":1,"ready":true,"intent":{"#));
    assert_eq!(failed.status.code(), Some(1));
    assert!(stdout(&failed).starts_with(r#"{"schema_version":1,"ready":false,"#));
}

#[test]
fn the_intent_flag_chooses_the_intent_dir() {
    let home = home_with_intent();
    let elsewhere = tempfile::tempdir().expect("temp dir");

    let output = Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home.path())
        .args(["--intent"])
        .arg(elsewhere.path())
        .arg("doctor")
        .output()
        .expect("run emukeep");

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert!(stdout(&output).contains(&format!("intent dir: {}\n", elsewhere.path().display())));
}
