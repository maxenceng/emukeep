//! `emukeep apply` run as a binary on a temp home: a clean environment, never the real one.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const GENERIC: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n\
                       [process]\nname = \"emukeep-absent\"\n\
                       [\"config.yml\".Video]\nScale = 200\n";

/// A home with a `demo` generic target whose config holds `Scale: 100` and an entry setting 200.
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

fn apply(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .arg("apply")
        .args(args)
        .output()
        .expect("run emukeep")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn config(home: &Path) -> String {
    fs::read_to_string(home.join(".config/demo/config.yml")).expect("read the config")
}

#[test]
fn apply_writes_the_intent_prints_the_outcome_and_exits_zero() {
    let home = home_with_intent();

    let output = apply(home.path(), &[]);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(text.starts_with("written    demo\n"), "{text}");
    assert!(
        text.ends_with("\n1 written, 0 unchanged, 0 skipped, 0 refused, 0 failed\n"),
        "{text}"
    );
    assert_eq!(config(home.path()), "Video:\n  Scale: 200\n");
}

#[test]
fn a_second_apply_changes_nothing() {
    let home = home_with_intent();
    apply(home.path(), &[]);

    let output = apply(home.path(), &[]);

    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).starts_with("unchanged  demo\n"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn dry_run_lists_the_changes_and_writes_nothing() {
    let home = home_with_intent();

    let output = apply(home.path(), &["--dry-run"]);

    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(
        text.starts_with("dry run, nothing is written\nwould write  demo\n"),
        "{text}"
    );
    assert!(text.contains("config.yml › Video › Scale"), "{text}");
    assert_eq!(config(home.path()), "Video:\n  Scale: 100\n");
}

#[test]
fn json_prints_the_report_with_the_same_exit_codes() {
    let home = home_with_intent();

    let ok = apply(home.path(), &["--json", "demo"]);
    let refused = apply(home.path(), &["--json", "nope"]);

    assert_eq!(ok.status.code(), Some(0));
    assert!(stdout(&ok).starts_with(r#"{"schema_version":1,"dry_run":false,"succeeded":true,"display":null,"targets":[{"target":"demo","status":"written""#), "{}", stdout(&ok));
    assert_eq!(refused.status.code(), Some(1));
    assert!(stdout(&refused).contains(r#""succeeded":false"#));
}

#[test]
fn a_name_the_intent_does_not_hold_is_refused_with_a_non_zero_exit() {
    let home = home_with_intent();

    let output = apply(home.path(), &["nope"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains("refused    nope: the intent has no target `nope`"),
        "{}",
        stdout(&output)
    );
    assert_eq!(config(home.path()), "Video:\n  Scale: 100\n");
}

#[test]
fn no_intent_dir_stops_the_command_with_the_missing_check_on_stderr() {
    let home = tempfile::tempdir().expect("temp dir");

    let output = apply(home.path(), &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("missing  intent dir: the intent dir")
    );
    assert!(stdout(&output).is_empty());
}

#[test]
fn force_is_a_flag_of_apply() {
    let home = home_with_intent();

    let output = apply(home.path(), &["--force"]);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
}

const PROFILES: &str = "[profile.tv]\nmatch = { device = \"deck-docked\" }\n[profile.tv.demo.\"config.yml\".Video]\nMode = 2\n\
                        [profile.default]\n";

/// A home whose `demo` has no global entry and holds `Mode: 1`, which the profile `tv` sets.
fn home_with_profiles() -> tempfile::TempDir {
    let home = home_with_intent();
    write(
        home.path(),
        ".config/demo/config.yml",
        "Video:\n  Mode: 1\n",
    );
    write(
        home.path(),
        ".config/emukeep/emulators/demo.toml",
        &GENERIC[..GENERIC.find("[\"config.yml\".Video]").expect("the entry")],
    );
    write(home.path(), ".config/emukeep/emukeep.toml", PROFILES);
    home
}

/// `apply` with a sysfs that holds nothing, so what the machine is never decides the profile.
fn apply_with(home: &Path, args: &[&str], profile_variable: Option<&str>) -> Output {
    let sysfs = home.join("sysfs");
    fs::create_dir_all(&sysfs).expect("sysfs dir");
    let mut command = Command::new(env!("CARGO_BIN_EXE_emukeep"));
    command
        .env_clear()
        .env("HOME", home)
        .env("EMUKEEP_SYSFS", sysfs)
        .arg("apply")
        .args(args);
    if let Some(name) = profile_variable {
        command.env("EMUKEEP_PROFILE", name);
    }
    command.output().expect("run emukeep")
}

#[test]
fn a_profile_that_does_not_match_is_not_written_and_default_is_named_with_why() {
    let home = home_with_profiles();

    let output = apply_with(home.path(), &[], None);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(config(home.path()), "Video:\n  Mode: 1\n");
    let text = stdout(&output);
    assert!(text.contains("display profile `default`"), "{text}");
}

#[test]
fn profile_forces_a_profile_and_the_variable_does_too_but_the_flag_wins() {
    let home = home_with_profiles();
    let both = apply_with(home.path(), &["--profile", "default"], Some("tv"));
    assert_eq!(both.status.code(), Some(0), "{}", stdout(&both));
    assert_eq!(config(home.path()), "Video:\n  Mode: 1\n", "the flag wins");

    let output = apply_with(home.path(), &[], Some("tv"));

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(config(home.path()), "Video:\n  Mode: 2\n");
    assert!(
        stdout(&output).contains("display profile `tv`"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn an_unknown_profile_is_refused_listing_the_names_and_nothing_is_written() {
    let home = home_with_profiles();

    let output = apply_with(home.path(), &["--profile", "couch"], None);

    assert_eq!(output.status.code(), Some(1));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(
        err.contains("`couch`") && err.contains("tv, default"),
        "{err}"
    );
    assert_eq!(config(home.path()), "Video:\n  Mode: 1\n");
}
