//! `emukeep import` run as a binary on a temp home, with a fake `systemctl`: the pass over the
//! watch folders, the paths it refuses, the lock, and the units `--install-watch` writes.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

/// A home with an empty intent and a `systemctl` that answers for `enabled` units.
fn home(enabled: &[&str]) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    let h = home.path();
    write(h, ".config/emukeep/emukeep.toml", "");
    let calls = h.join("systemctl-calls");
    let enabled: String = enabled
        .iter()
        .map(|unit| format!("[ \"$3\" = {unit} ] && exit 0\n"))
        .collect();
    fs::create_dir_all(h.join("usr/bin")).expect("bin");
    emukeep_testkit::write_executable(
        &h.join("usr/bin/systemctl"),
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\nif [ \"$2\" = is-enabled ]; then\n{enabled}exit 1\nfi\nexit 0\n",
            calls.display()
        ),
    );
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

/// ES-DE with a ROM folder for every system that has an importer, as ES-DE and EmuDeck make them.
fn es_de(h: &Path) {
    write(
        h,
        "ES-DE/settings/es_settings.xml",
        &format!(
            "<?xml version=\"1.0\"?>\n<string name=\"ROMDirectory\" value=\"{}/roms\" />\n",
            h.display()
        ),
    );
    for system in ["switch", "ps3", "ps4", "wiiu"] {
        fs::create_dir_all(h.join("roms").join(system)).expect("roms");
    }
}

/// Settled: last changed long ago.
fn settled(path: &Path) {
    fs::File::open(path)
        .expect("open")
        .set_modified(std::time::SystemTime::UNIX_EPOCH)
        .expect("time");
}

#[test]
fn a_wiiu_image_in_the_watch_folder_is_imported_into_es_des_folder() {
    let home = home(&[]);
    let h = home.path();
    es_de(h);
    write(h, "Downloads/wiiu/Game.wua", "bytes");
    settled(&h.join("Downloads/wiiu/Game.wua"));

    let output = emukeep(h, &["import"]);

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    assert_eq!(
        fs::read_to_string(h.join("roms/wiiu/Game.wua")).expect("imported"),
        "bytes"
    );
    assert!(!h.join("Downloads/wiiu/Game.wua").exists());
    assert!(
        !out(&output).contains("wiiu: not supported yet"),
        "{}",
        out(&output)
    );
}

#[test]
fn a_path_in_no_watch_folder_is_refused_with_exit_1() {
    let home = home(&[]);
    write(home.path(), "Elsewhere/Game.nsp", "bytes");
    let path = home.path().join("Elsewhere/Game.nsp");

    let output = emukeep(home.path(), &["import", path.to_str().expect("utf-8")]);

    assert_eq!(output.status.code(), Some(1), "{}", out(&output));
    assert!(
        out(&output).contains("is in no watch folder"),
        "{}",
        out(&output)
    );
    assert!(path.exists());
}

#[test]
fn a_path_named_with_its_system_is_imported_by_that_systems_importer() {
    let home = home(&[]);
    let h = home.path();
    es_de(h);
    write(h, "Elsewhere/Game.wua", "bytes");
    let path = h.join("Elsewhere/Game.wua");

    let output = emukeep(
        h,
        &["import", "--system", "wiiu", path.to_str().expect("utf-8")],
    );

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    assert!(h.join("roms/wiiu/Game.wua").is_file(), "{}", out(&output));
}

#[test]
fn a_system_with_no_paths_is_a_usage_error() {
    let home = home(&[]);

    let output = emukeep(home.path(), &["import", "--system", "switch"]);

    assert_eq!(output.status.code(), Some(2), "{}", out(&output));
}

#[test]
fn a_run_while_another_import_holds_the_lock_exits_0_and_says_so() {
    let home = home(&[]);
    let lock = home.path().join(".local/state/emukeep/import.lock");
    fs::create_dir_all(lock.parent().expect("a parent")).expect("state");
    let mut holder = Command::new("/bin/sh")
        .args([
            "-c",
            "exec 9>>\"$1\" && flock --exclusive 9 && : > \"$1.held\" && exec /bin/sleep 30",
            "sh",
        ])
        .arg(&lock)
        .stdin(Stdio::null())
        .spawn()
        .expect("start the holder");
    let held = lock.with_extension("lock.held");
    let began = std::time::Instant::now();
    while !held.exists() {
        assert!(
            began.elapsed().as_secs() < 5,
            "the holder never took the lock"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    let output = emukeep(home.path(), &["import"]);
    holder.kill().expect("stop the holder");
    holder.wait().expect("reap it");

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    assert!(
        out(&output).contains("another import is running"),
        "{}",
        out(&output)
    );
}

#[test]
fn install_watch_writes_the_units_makes_the_folders_and_enables_them() {
    let home = home(&[]);

    let output = emukeep(home.path(), &["import", "--install-watch"]);

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    let units = home.path().join(".config/systemd/user");
    let path = fs::read_to_string(units.join("emukeep-import.path")).expect("path unit");
    for system in ["switch", "ps3", "ps4", "wiiu"] {
        let folder = home.path().join("Downloads").join(system);
        assert!(
            path.contains(&format!("PathChanged={}", folder.display())),
            "{path}"
        );
        assert!(folder.is_dir());
    }
    let service = fs::read_to_string(units.join("emukeep-import.service")).expect("service");
    assert!(service.contains(" import\n"), "{service}");
    let calls = fs::read_to_string(home.path().join("systemctl-calls")).expect("systemctl ran");
    assert!(
        calls.contains("--user enable --now emukeep-import.timer"),
        "{calls}"
    );
}

#[test]
fn install_watch_refuses_while_emuscripts_units_are_enabled() {
    let home = home(&["emu-import.path", "emu-import.timer"]);

    let output = emukeep(home.path(), &["import", "--install-watch"]);

    assert_eq!(output.status.code(), Some(1), "{}", out(&output));
    assert!(
        out(&output).contains("systemctl --user disable --now emu-import.path emu-import.timer"),
        "{}",
        out(&output)
    );
    assert!(!home.path().join(".config/systemd/user").exists());
}

#[test]
fn an_intent_doctor_refuses_stops_the_import_with_exit_1_and_touches_nothing() {
    let home = home(&[]);
    write(
        home.path(),
        ".config/emukeep/emukeep.toml",
        "[import.watch]\nnes = \"~/Downloads/nes\"\n",
    );
    write(home.path(), "Downloads/switch/Game.nsp", "bytes");

    let output = emukeep(home.path(), &["import"]);

    assert_eq!(output.status.code(), Some(1), "{}", out(&output));
    assert!(
        out(&output).contains("`nes` is no system `import` handles"),
        "{}",
        out(&output)
    );
    assert!(home.path().join("Downloads/switch/Game.nsp").exists());
    assert!(!home.path().join(".local/state/emukeep/import.log").exists());
}

#[test]
fn a_switch_base_game_in_the_watch_folder_is_imported_into_es_des_folder() {
    let home = home(&[]);
    let h = home.path();
    es_de(h);
    let game = h.join("Downloads/switch/Game [0100AAAA00000000].nsp");
    fs::create_dir_all(game.parent().expect("a parent")).expect("folder");
    fs::write(&game, emukeep_testkit::switch::nsp(None)).expect("write");
    settled(&game);

    let output = emukeep(h, &["import"]);

    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    assert!(
        h.join("roms/switch/Game [0100AAAA00000000].nsp").exists(),
        "{}",
        out(&output)
    );
    assert!(!game.exists());
    assert!(!out(&output).contains("switch: not supported yet"));
}
