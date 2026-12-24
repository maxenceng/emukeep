//! `emukeep merge-discs` run as a binary on a temp home: it merges, a dry run writes nothing, and
//! the exit code is 1 for a refusal and 0 when only a system is skipped.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

/// A home with ES-DE, two psx discs started by DuckStation, and two 3do discs.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    let h = home.path();
    write(
        h,
        "ES-DE/settings/es_settings.xml",
        &format!(
            "<?xml version=\"1.0\"?>\n<string name=\"MediaDirectory\" value=\"{0}/media\" />\n<string name=\"ROMDirectory\" value=\"{0}/roms\" />\n",
            h.display()
        ),
    );
    write(h, ".config/emukeep/emukeep.toml", "");
    write(
        h,
        "ES-DE/gamelists/psx/gamelist.xml",
        "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>DuckStation (Standalone)</label>\n</alternativeEmulator>\n<gameList />\n",
    );
    for file in [
        "roms/psx/Game (USA) (Disc 1).chd",
        "roms/psx/Game (USA) (Disc 2).chd",
        "roms/3do/Other (USA) (Disc 1).chd",
        "roms/3do/Other (USA) (Disc 2).chd",
    ] {
        write(h, file, "disc");
    }
    fs::create_dir_all(h.join("media")).expect("media");
    fs::create_dir_all(h.join("usr/bin")).expect("bin");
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

fn out(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_dry_run_lists_the_merge_and_the_skipped_system_and_writes_nothing() {
    let home = home();

    let output = emukeep(home.path(), &["merge-discs", "--dry-run"]);

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    let text = out(&output);
    assert!(text.contains("Game (USA)"), "{text}");
    assert!(text.contains("3do"), "{text}");
    assert!(
        home.path()
            .join("roms/psx/Game (USA) (Disc 1).chd")
            .exists()
    );
    assert!(!home.path().join("roms/psx/Game (USA).m3u").exists());
}

#[test]
fn a_run_merges_the_set_and_a_skipped_system_alone_exits_0() {
    let home = home();

    let output = emukeep(home.path(), &["merge-discs"]);

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    assert!(
        home.path()
            .join("roms/psx/Game (USA).m3u/Game (USA).m3u")
            .is_file()
    );
    assert!(
        home.path()
            .join("roms/3do/Other (USA) (Disc 1).chd")
            .is_file()
    );
}

#[test]
fn es_de_not_found_is_a_refusal_with_exit_1() {
    let home = home();
    fs::remove_dir_all(home.path().join("ES-DE")).unwrap();

    let output = emukeep(home.path(), &["merge-discs"]);

    assert_eq!(output.status.code(), Some(1), "{}", out(&output));
    assert!(
        home.path()
            .join("roms/psx/Game (USA) (Disc 1).chd")
            .exists()
    );
}
