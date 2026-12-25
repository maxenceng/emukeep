//! `emukeep prune` run as a binary on a temp copy of a fixture home: a clean environment, never the
//! real one.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const GAME: &str = ".config/PCSX2/gamesettings/SLUS-21269_28703748.ini";
/// `PCSX2.ini` of the fixture holds `upscale_multiplier = 4` and `EnablePatches = true`.
const REDUNDANT: &str = "[EmuCore/GS]\nupscale_multiplier = 4\nOther = 1\n";

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create a folder");
    for entry in fs::read_dir(from).expect("read a folder") {
        let entry = entry.expect("entry");
        let target = to.join(entry.file_name());
        let kind = entry.file_type().expect("type");
        if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else if kind.is_symlink() {
            let link = fs::read_link(entry.path()).expect("link");
            std::os::unix::fs::symlink(link, &target).expect("symlink");
        } else {
            fs::copy(entry.path(), &target).expect("copy a file");
        }
    }
}

/// A PCSX2 home with one game file and an empty intent for the target.
fn home(game: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../emukeep-core/tests/fixtures/homes/pcsx2-native/home");
    copy_tree(&fixture, home.path());
    write(home.path(), GAME, game);
    write(home.path(), ".config/emukeep/emulators/pcsx2.toml", "");
    home
}

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

fn prune(home: &Path, state: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("usr/bin"))
        .env("XDG_STATE_HOME", state)
        .arg("prune")
        .args(args)
        .output()
        .expect("run emukeep")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn read(home: &Path, relative: &str) -> String {
    fs::read_to_string(home.join(relative)).expect("read a file")
}

#[test]
fn the_dry_run_lists_what_is_redundant_writes_nothing_and_exits_zero() {
    let home = home(REDUNDANT);
    let state = home.path().join("state");

    let output = prune(home.path(), &state, &[]);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(text.contains("upscale_multiplier"), "{text}");
    assert_eq!(read(home.path(), GAME), REDUNDANT);
    assert!(!state.exists(), "a dry run keeps nothing");
}

#[test]
fn apply_backs_the_file_up_prints_the_folder_and_removes_the_key() {
    let home = home(REDUNDANT);
    let state = home.path().join("state");

    let output = prune(home.path(), &state, &["--apply"]);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(read(home.path(), GAME), "[EmuCore/GS]\nOther = 1\n");
    let text = stdout(&output);
    let folder = state.join("emukeep/backups/prune");
    assert!(text.contains(&folder.display().to_string()), "{text}");
    let runs: Vec<_> = fs::read_dir(&folder).expect("the prune backups").collect();
    assert_eq!(runs.len(), 1);
    let run = runs[0].as_ref().expect("a run").path();
    assert!(run.join("pcsx2/manifest.toml").is_file());
    assert!(
        fs::read_dir(run.join("pcsx2/files"))
            .expect("copies")
            .any(
                |copy| fs::read_to_string(copy.expect("copy").path()).is_ok_and(|t| t == REDUNDANT)
            )
    );
}

#[test]
fn a_file_whose_backup_fails_is_not_changed_and_the_exit_is_not_zero() {
    let home = home(REDUNDANT);
    // The state folder is under a file, so nothing can be created in it.
    write(home.path(), "blocker", "x");
    let state = home.path().join("blocker/state");

    let output = prune(home.path(), &state, &["--apply"]);

    assert_ne!(output.status.code(), Some(0), "{}", stdout(&output));
    assert_eq!(read(home.path(), GAME), REDUNDANT);
}

#[test]
fn nothing_found_exits_zero() {
    let home = home("[EmuCore/GS]\nupscale_multiplier = 2\n");
    let state = home.path().join("state");

    let output = prune(home.path(), &state, &["--apply"]);

    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
    assert!(!state.exists());
}

#[test]
fn a_flag_the_command_lacks_is_the_parsers_error_with_exit_two() {
    let home = home(REDUNDANT);

    let output = prune(home.path(), &home.path().join("state"), &["--dry-run"]);

    assert_eq!(output.status.code(), Some(2));
}
