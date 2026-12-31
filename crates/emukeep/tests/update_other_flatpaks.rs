//! `emukeep update` and `--list-other-flatpaks` run as a binary on a temp home with a stand-in
//! `flatpak`: what is listed, what is left off, and that the option only reads. The stand-in calls
//! external commands by absolute path: a script under a fixture PATH loses them silently.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DOLPHIN: &str = "org.DolphinEmu.dolphin-emu";
const INSTALLED: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";

/// What `flatpak list` prints of each installation.
const USER_APPS: &str = "printf 'com.google.Chrome/x86_64/stable\\norg.DolphinEmu.dolphin-emu/x86_64/stable\\norg.ppsspp.PPSSPP/x86_64/stable\\n'";
const SYSTEM_APPS: &str = "printf 'org.DolphinEmu.dolphin-emu/x86_64/stable\\n'";

const OTHERS: &str = "user app/com.google.Chrome/x86_64/stable\n\
                      user app/org.ppsspp.PPSSPP/x86_64/stable\n";

/// What is said of the Dolphin of the system installation, beside the one that is followed.
const SECOND_COPY: &str = "the intent names dolphin and emukeep follows another copy of it: update this one by hand, or uninstall it";

const PPSSPP: &str = "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini\", format = \"ini\" }\n";

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

/// A `flatpak` that logs what it is run with, lists with `user` and `system`, and fails anything
/// else.
fn flatpak(home: &Path, user: &str, system: &str) {
    let path = home.join("usr/bin/flatpak");
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    emukeep_testkit::write_executable(
        &path,
        format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> {log}\n\
             case \"$1 $2\" in\n\
               'list --user') {user};;\n\
               'list --system') {system};;\n\
               'ps '*) exit 0;;\n\
               *) exit 1;;\n\
             esac\n",
            log = home.join("calls.log").display(),
        ),
    );
}

/// A home with Dolphin in the user installation, and an intent that names it and PPSSPP.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    let app = home.path().join(".local/share/flatpak/app").join(DOLPHIN);
    fs::create_dir_all(app.join("x86_64/stable").join(INSTALLED)).expect("mkdir");
    symlink(INSTALLED, app.join("x86_64/stable/active")).expect("link");
    symlink("x86_64/stable", app.join("current")).expect("link");
    write(home.path(), ".config/emukeep/emulators/dolphin.toml", "");
    write(home.path(), ".config/emukeep/emulators/ppsspp.toml", PPSSPP);
    flatpak(home.path(), USER_APPS, SYSTEM_APPS);
    home
}

fn emukeep(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("usr/bin"))
        .env("FLATPAK_SYSTEM_DIR", home.join("system-flatpak"))
        // Nothing listens there, so no test asks the real network.
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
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

fn calls(home: &Path) -> String {
    fs::read_to_string(home.join("calls.log")).unwrap_or_default()
}

/// Every file of the home with its bytes, but the stand-in's log.
fn files(folder: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(folder).expect("read the home") {
        let entry = entry.expect("an entry");
        let kind = entry.file_type().expect("a type");
        if kind.is_dir() {
            into.insert(entry.path(), Vec::new());
            files(&entry.path(), into);
        } else if entry.file_name() != "calls.log" {
            into.insert(entry.path(), fs::read(entry.path()).unwrap_or_default());
        }
    }
}

fn snapshot(home: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    files(home, &mut all);
    all
}

#[test]
fn the_option_prints_the_other_apps_and_only_reads() {
    let home = home();
    let before = snapshot(home.path());

    let output = emukeep(home.path(), &["update", "--list-other-flatpaks"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), OTHERS);
    assert_eq!(
        stderr(&output),
        format!(
            "flatpak system app/org.DolphinEmu.dolphin-emu/x86_64/stable: left off the list: {SECOND_COPY}\n"
        )
    );
    assert_eq!(
        calls(home.path()),
        "list --user --app --columns=ref\nlist --system --app --columns=ref\n"
    );
    assert_eq!(snapshot(home.path()), before);
}

#[test]
fn a_full_update_lists_them_and_not_the_dolphin_it_failed_to_update() {
    let home = home();

    let output = emukeep(home.path(), &["update"]);

    let said = stdout(&output);
    assert!(said.contains("dolphin: failed:"), "{said}");
    let listed: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("flatpak "))
        .collect();
    assert_eq!(
        listed,
        OTHERS
            .lines()
            .map(|app| format!("flatpak {app}: not updated by emukeep"))
            .chain([format!(
                "flatpak system app/org.DolphinEmu.dolphin-emu/x86_64/stable: not updated by emukeep: {SECOND_COPY}"
            )])
            .collect::<Vec<_>>(),
        "{said}"
    );
}

#[test]
fn an_update_of_named_emulators_lists_none() {
    let home = home();

    let output = emukeep(home.path(), &["update", "ppsspp"]);

    assert!(!stdout(&output).contains("Chrome"), "{}", stdout(&output));
    assert!(
        !calls(home.path()).contains("list "),
        "{}",
        calls(home.path())
    );
}

#[test]
fn an_app_of_an_emulator_that_cannot_be_read_is_left_off_and_said_on_stderr() {
    let home = home();
    // `current` no longer leads to a commit.
    let app = home.path().join(".local/share/flatpak/app").join(DOLPHIN);
    fs::remove_file(app.join("current")).expect("unlink");
    fs::create_dir_all(app.join("current/active")).expect("mkdir");

    let output = emukeep(home.path(), &["update", "--list-other-flatpaks"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "user app/com.google.Chrome/x86_64/stable\nuser app/org.ppsspp.PPSSPP/x86_64/stable\n"
    );
    let said = stderr(&output);
    assert!(
        said.contains(
            "flatpak system app/org.DolphinEmu.dolphin-emu/x86_64/stable: left off the list: the installed commit of dolphin cannot be read"
        ),
        "{said}"
    );
}

#[test]
fn an_intent_that_cannot_be_read_prints_no_app_and_exits_1() {
    for text in [Some("not = [toml"), None] {
        let home = home();
        match text {
            Some(text) => write(home.path(), ".config/emukeep/emulators/dolphin.toml", text),
            None => fs::remove_dir_all(home.path().join(".config/emukeep")).expect("remove"),
        }

        let output = emukeep(home.path(), &["update", "--list-other-flatpaks"]);

        assert_eq!(output.status.code(), Some(1), "{text:?}");
        assert_eq!(stdout(&output), "", "{text:?}");
        assert!(
            stderr(&output).contains("intent dir"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn a_flatpak_that_cannot_list_prints_no_app_and_exits_1() {
    let home = home();
    flatpak(home.path(), USER_APPS, "echo 'error: broken' >&2; exit 1");

    let output = emukeep(home.path(), &["update", "--list-other-flatpaks"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("broken"), "{}", stderr(&output));
}

#[test]
fn without_flatpak_the_option_prints_nothing_and_a_full_update_still_runs() {
    let home = home();
    fs::remove_file(home.path().join("usr/bin/flatpak")).expect("remove");

    let listed = emukeep(home.path(), &["update", "--list-other-flatpaks"]);
    let updated = emukeep(home.path(), &["update"]);

    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    assert_eq!(stdout(&listed), "");
    let said = stdout(&updated);
    assert!(said.contains("ppsspp: not updated by emukeep"), "{said}");
    assert!(!said.contains("note:"), "{said}");
}

#[test]
fn es_de_and_vita3k_are_said_to_update_themselves_only_when_the_intent_names_them() {
    let home = home();
    let unnamed = stdout(&emukeep(home.path(), &["update"]));
    write(
        home.path(),
        ".config/emukeep/emulators/vita3k.toml",
        "[paths]\n\"config.yml\" = { path = \"~/.config/Vita3K/config.yml\", format = \"yaml\" }\n",
    );
    write(
        home.path(),
        ".config/emukeep/emukeep.toml",
        "[frontend.esde]\n",
    );

    let named = stdout(&emukeep(home.path(), &["update"]));

    for name in ["esde", "vita3k"] {
        let line = format!(
            "{name}: not updated by emukeep: it updates itself, while the update check in its settings is on"
        );
        assert!(named.contains(&line), "{named}");
        assert!(!unnamed.contains(&format!("{name}:")), "{unnamed}");
    }
}

#[test]
fn the_option_takes_no_emulator_and_no_timer_flag() {
    let home = home();

    for other in ["dolphin", "--install-timer", "--scheduled"] {
        let output = emukeep(home.path(), &["update", "--list-other-flatpaks", other]);

        assert_eq!(
            output.status.code(),
            Some(2),
            "{other}: {}",
            stderr(&output)
        );
    }
    assert_eq!(calls(home.path()), "");
}
