//! `emukeep check-update` run as a binary on a temp home: what it refuses before anything is
//! probed, with exit 3 and the reason, as text and as JSON.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const GENERIC: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n\
                       [process]\nname = \"emukeep-absent\"\n\
                       [\"config.yml\".Video]\nScale = 200\n";

/// An executable file at `relative`, written from a child process.
fn executable(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    emukeep_testkit::write_executable(&path, text);
}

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
    home
}

/// A home with an Eden install and an entry for it, on a machine with no gamescope.
fn eden_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    executable(home.path(), "usr/bin/eden", "#!/bin/sh\n");
    write(
        home.path(),
        "usr/share/metainfo/dev.eden_emu.eden.metainfo.xml",
        "<releases><release version=\"v0.2.1\"/></releases>",
    );
    write(
        home.path(),
        ".config/eden/qt-config.ini",
        "[Renderer]\nresolution_setup\\default=false\nresolution_setup=6\n",
    );
    write(
        home.path(),
        ".config/emukeep/emulators/eden.toml",
        "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n",
    );
    home
}

fn check_update(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("usr/bin"))
        .arg("check-update")
        .args(args)
        .output()
        .expect("run emukeep")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn naming_no_build_is_refused_with_exit_3_and_says_what_to_give() {
    let home = generic_home();

    let output = check_update(home.path(), &["demo"]);

    assert_eq!(output.status.code(), Some(3), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("--build PATH or --candidate"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn arguments_clap_cannot_read_are_refused_with_exit_3_never_2() {
    let home = generic_home();

    for args in [
        &["demo", "--build", "/nowhere", "--timeout", "abc"][..],
        &["demo", "--bogus"],
        &[],
    ] {
        let output = check_update(home.path(), args);

        assert_eq!(
            output.status.code(),
            Some(3),
            "{args:?}: {}",
            stdout(&output)
        );
        assert!(
            stdout(&output).contains("cannot be read"),
            "{}",
            stdout(&output)
        );
    }
    let output = check_update(home.path(), &["demo", "--json", "--timeout", "abc"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(
        stdout(&output).contains("\"refused\""),
        "{}",
        stdout(&output)
    );
}

#[test]
fn naming_both_a_build_and_a_candidate_is_refused_with_exit_3() {
    let home = generic_home();

    let output = check_update(home.path(), &["demo", "--build", "/nowhere", "--candidate"]);

    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn a_generic_target_is_refused_with_exit_3_naming_why() {
    let home = generic_home();

    let output = check_update(home.path(), &["demo", "--build", "/nowhere"]);

    assert_eq!(output.status.code(), Some(3), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("generic target"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn an_emulator_the_intent_does_not_name_is_refused_with_exit_3() {
    let home = generic_home();

    let output = check_update(home.path(), &["cemu", "--build", "/nowhere"]);

    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("cemu"), "{}", stdout(&output));
}

#[test]
fn a_missing_gamescope_refuses_before_anything_is_probed_and_json_says_so() {
    let home = eden_home();

    let output = check_update(home.path(), &["eden", "--build", "/nowhere", "--json"]);

    assert_eq!(output.status.code(), Some(3), "{}", stdout(&output));
    let json = stdout(&output);
    assert!(json.contains("\"verdict\""), "{json}");
    assert!(json.contains("gamescope"), "{json}");
}

#[test]
fn no_intent_dir_is_refused_with_exit_3() {
    let home = tempfile::tempdir().expect("temp dir");

    let output = check_update(home.path(), &["eden", "--build", "/nowhere"]);

    assert_eq!(output.status.code(), Some(3), "{}", stdout(&output));
}

fn generic_named(name: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    write(
        home.path(),
        &format!(".config/{name}/config.yml"),
        "Video:\n  Scale: 100\n",
    );
    write(
        home.path(),
        &format!(".config/emukeep/emulators/{name}.toml"),
        &GENERIC.replace("demo", name),
    );
    home
}

#[test]
fn each_generic_target_is_refused_with_exit_3_naming_why() {
    for name in ["ppsspp", "primehack"] {
        let home = generic_named(name);

        let output = check_update(home.path(), &[name, "--build", "/nowhere"]);

        assert_eq!(output.status.code(), Some(3), "{name}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("generic target"),
            "{name}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn a_target_with_an_adapter_that_cannot_probe_is_refused_with_exit_3_naming_why() {
    for name in ["rpcs3", "shadps4"] {
        let home = generic_named(name);

        let output = check_update(home.path(), &[name, "--build", "/nowhere"]);

        assert_eq!(output.status.code(), Some(3), "{name}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("probing a build is not supported"),
            "{name}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn es_de_and_emudeck_are_refused_with_exit_3_as_frontends() {
    let home = tempfile::tempdir().expect("temp dir");
    write(
        home.path(),
        ".config/emukeep/emukeep.toml",
        "[frontend.esde]\nplace = [\"es_systems.xml\"]\n\n[frontend.emudeck.\"settings.sh\"]\nautoMapCemu = false\n",
    );
    write(
        home.path(),
        ".config/emukeep/files/es_systems.xml",
        "<systemList/>",
    );
    write(
        home.path(),
        ".config/EmuDeck/settings.sh",
        "autoMapCemu=true\n",
    );

    for name in ["esde", "emudeck"] {
        let output = check_update(home.path(), &[name, "--build", "/nowhere"]);

        assert_eq!(output.status.code(), Some(3), "{name}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("frontend"),
            "{name}: {}",
            stdout(&output)
        );
    }
}
