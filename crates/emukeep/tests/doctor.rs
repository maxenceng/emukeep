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

const EMUDECK_JSON: &str = "{\n  \"automap\": {\n    \"dolphin\": false,\n    \"yuzu\": false,\n    \"cemu\": false\n  }\n}\n";

/// `home_with_intent` with EmuDeck's two settings files, AutoMap on for Dolphin in the script
/// only.
fn home_with_emudeck() -> tempfile::TempDir {
    let home = home_with_intent();
    write(home.path(), ".config/EmuDeck/settings.json", EMUDECK_JSON);
    write(
        home.path(),
        ".config/EmuDeck/settings.sh",
        "autoMapDolphin=true\nautoMapCemu=false\nautoMapSwitch=false\n",
    );
    home
}

#[test]
fn a_machine_without_emudeck_says_automap_does_not_apply_under_pads() {
    let home = home_with_intent();

    let output = doctor(home.path(), &[]);

    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output)
            .contains("ready    EmuDeck AutoMap: does not apply: EmuDeck is not installed"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn emudeck_automap_is_reported_for_each_emulator_without_failing_the_report() {
    let home = home_with_emudeck();

    let output = doctor(home.path(), &[]);

    let text = stdout(&output);
    assert_eq!(
        output.status.code(),
        Some(0),
        "a warning is not a failure: {text}"
    );
    assert!(text.contains("warning  AutoMap of dolphin: on:"), "{text}");
    assert!(text.contains("ready    AutoMap of cemu: off:"), "{text}");
    assert!(text.contains("ready    AutoMap of ryubing: off:"), "{text}");
    assert!(
        text.contains(
            "warning  EmuDeck settings agree: settings.json and settings.sh disagree about dolphin"
        ),
        "{text}"
    );
    // Only `pads` lists it: `apply` is not stopped, nor told.
    let apply_section = text.split("\nlaunch\n").next().expect("a section");
    assert!(!apply_section.contains("AutoMap"), "{apply_section}");
}

#[test]
fn the_display_check_names_the_matched_profile_and_a_forced_unknown_one_stops_the_exit_code() {
    let home = home_with_intent();
    write(
        home.path(),
        ".config/emukeep/emukeep.toml",
        "[profile.tv]\nmatch = { device = \"deck-docked\" }\n[profile.default]\n",
    );
    let sysfs = home.path().join("sysfs");
    fs::create_dir_all(&sysfs).expect("sysfs dir");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_emukeep"))
            .env_clear()
            .env("HOME", home.path())
            .env("EMUKEEP_SYSFS", &sysfs)
            .arg("doctor")
            .args(args)
            .output()
            .expect("run emukeep")
    };

    let output = run(&[]);
    let text = stdout(&output);
    assert!(text.contains("display"), "{text}");
    assert!(text.contains("profile `default`"), "{text}");
    assert!(text.contains("device: desktop"), "{text}");
    assert!(text.contains("output size: unknown"), "{text}");

    let forced = run(&["--profile", "couch"]);
    assert_eq!(forced.status.code(), Some(1), "{}", stdout(&forced));
    assert!(stdout(&forced).contains("`couch`"), "{}", stdout(&forced));
}
