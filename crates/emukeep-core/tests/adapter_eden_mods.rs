//! Eden's mods: a folder placed whole under `load/<TITLEID>/`, and enabled by taking its name off
//! the game's disabled add-ons in `qt-config.ini`.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{Adapter, AdapterError, EdenAdapter, GameFiles, Host, Run};
use emukeep_core::intent::Content;
use support::duckstation::{enable, files, place};
use support::homes::Home;

const FILE: &str = "custom.ini";
const GAME: &str = "01007300020FA000";

fn native(home: &Home) -> EdenAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    EdenAdapter::new("eden", host)
}

fn load(home: &Home) -> PathBuf {
    home.path().join(".local/share/eden/load")
}

fn config(home: &Home) -> PathBuf {
    home.path().join(".config/eden/qt-config.ini")
}

/// Stages `contents` in order for `game`, as `apply` does: placing before enabling.
fn stage(
    adapter: &dyn Adapter,
    game: &str,
    source: &Path,
    contents: &[Content],
) -> Result<GameFiles, AdapterError> {
    let install = &adapter.installs()[0];
    let mut game_files = GameFiles::new(adapter.open_game(install, game, FILE)?);
    for content in contents {
        adapter.stage_content(
            install,
            game,
            &mut game_files,
            source,
            content,
            &Run::empty(),
        )?;
    }
    Ok(game_files)
}

fn save(files: &GameFiles) {
    for file in files.changed() {
        file.save().expect("saved");
    }
    for folder in &files.folders {
        folder.place().expect("placed").commit();
    }
}

#[test]
fn a_folder_is_placed_as_a_mod_of_the_game_holding_exactly_what_files_holds() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let source = files(&[
        ("mods/Fresh/exefs/main.pchtxt", "patch"),
        ("mods/Fresh/romfs/data.bin", "data"),
    ]);

    let staged = stage(&adapter, GAME, source.path(), &[place("mods/Fresh")]).expect("staged");
    assert!(
        !load(&home).join(GAME).join("Fresh").exists(),
        "staging writes nothing"
    );
    save(&staged);

    let placed = load(&home).join(GAME).join("Fresh");
    assert_eq!(
        fs::read_to_string(placed.join("exefs/main.pchtxt")).unwrap(),
        "patch"
    );
    assert_eq!(
        fs::read_to_string(placed.join("romfs/data.bin")).unwrap(),
        "data"
    );
}

#[test]
fn an_identical_folder_is_left_untouched_and_a_different_one_is_replaced() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let mod_a = load(&home).join(GAME).join("ModA");
    let same = files(&[
        ("ModA/exefs/main.pchtxt", "@nsobid-0000\n# ModA\n"),
        ("ModA/README.txt", "ModA\n"),
    ]);

    let staged = stage(&adapter, GAME, same.path(), &[place("ModA")]).expect("staged");
    assert!(staged.folders.is_empty(), "nothing to place");
    assert_eq!(staged.changed().count(), 0);

    fs::write(mod_a.join("stale.txt"), "not in files").expect("write a stale file");
    let staged = stage(&adapter, GAME, same.path(), &[place("ModA")]).expect("staged");
    assert_eq!(
        staged.folders.len(),
        1,
        "a folder with an extra file differs"
    );
    save(&staged);
    assert!(
        !mod_a.join("stale.txt").exists(),
        "files not in files/ are removed"
    );
    assert!(mod_a.join("README.txt").exists());
}

#[test]
fn the_other_mods_of_the_game_and_other_games_are_never_touched() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let source = files(&[("ModA/changed.txt", "x")]);
    let before_b = fs::read_to_string(load(&home).join(GAME).join("ModB/README.txt")).unwrap();

    save(&stage(&adapter, GAME, source.path(), &[place("ModA")]).expect("staged"));

    assert_eq!(
        fs::read_to_string(load(&home).join(GAME).join("ModB/README.txt")).unwrap(),
        before_b
    );
    assert!(
        load(&home)
            .join("0100000000010000/ModA/exefs/main.pchtxt")
            .exists()
    );
}

#[test]
fn a_symlink_at_the_destination_is_replaced_and_never_written_through() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let elsewhere = home.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("keep.txt"), "mine").unwrap();
    let link = load(&home).join(GAME).join("Linked");
    symlink(&elsewhere, &link).unwrap();
    let source = files(&[("Linked/new.txt", "new")]);

    save(&stage(&adapter, GAME, source.path(), &[place("Linked")]).expect("staged"));

    assert!(!fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(link.join("new.txt")).unwrap(), "new");
    assert!(!elsewhere.join("new.txt").exists());
    assert_eq!(
        fs::read_to_string(elsewhere.join("keep.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn a_file_a_missing_path_and_one_outside_files_are_not_mods_and_two_different_folders_clash() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let source = files(&[
        ("one/Mod/a.txt", "1"),
        ("two/Mod/a.txt", "2"),
        ("same/Mod/a.txt", "1"),
        ("loose.txt", "x"),
    ]);

    for refused in ["loose.txt", "missing", "../escape", "/abs"] {
        assert!(
            stage(&adapter, GAME, source.path(), &[place(refused)]).is_err(),
            "{refused}"
        );
    }
    let clash = stage(
        &adapter,
        GAME,
        source.path(),
        &[place("one/Mod"), place("two/Mod")],
    );
    assert!(
        matches!(clash, Err(AdapterError::ContentConflict { .. })),
        "{:?}",
        clash.err()
    );
    let twice = stage(
        &adapter,
        GAME,
        source.path(),
        &[place("one/Mod"), place("same/Mod")],
    )
    .expect("the same folder twice is one");
    assert_eq!(twice.folders.len(), 1);
}

#[test]
fn a_mod_placed_globally_with_no_game_is_refused() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let source = files(&[("Mod/a.txt", "1")]);

    let err = adapter
        .place_content(source.path(), Path::new("Mod/a.txt"))
        .expect_err("refused");

    assert!(err.to_string().contains("a mod without a game"), "{err}");
    assert!(!load(&home).exists() || !load(&home).join("Mod").exists());
}

#[test]
fn enabling_takes_the_name_off_that_games_list_and_keeps_the_other_names_and_games() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let before = fs::read_to_string(config(&home)).unwrap();

    let staged = stage(&adapter, GAME, Path::new("/unused"), &[enable("ModA")]).expect("staged");
    save(&staged);

    let after = fs::read_to_string(config(&home)).unwrap();
    let expected = before.replace(
        "1\\disabled\\size=2\n1\\disabled\\1\\d\\default=false\n1\\disabled\\1\\d=ModA\n1\\disabled\\2\\d\\default=false\n1\\disabled\\2\\d=ModB\n",
        "1\\disabled\\size=1\n1\\disabled\\1\\d\\default=false\n1\\disabled\\1\\d=ModB\n",
    );
    assert_ne!(expected, before);
    assert_eq!(after, expected, "the other game's ModA stays off");
}

#[test]
fn enabling_a_mod_that_is_not_on_the_list_changes_nothing() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let other = "0100000000010000";

    // ModB is on the first game's list and not the second's, and the second has it on disk too.
    let on_disk = load(&home).join(other).join("ModB");
    fs::create_dir_all(&on_disk).unwrap();
    let staged = stage(&adapter, other, Path::new("/unused"), &[enable("ModB")]).expect("staged");

    assert_eq!(staged.changed().count(), 0);
}

#[test]
fn a_mod_placed_in_the_same_run_or_already_there_can_be_enabled_and_one_in_neither_is_refused() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let source = files(&[("Fresh/a.txt", "1")]);
    // `ModB` is on the list and a folder of the game; `Fresh` is on neither the list nor disk.
    let both = stage(
        &adapter,
        GAME,
        source.path(),
        &[place("Fresh"), enable("Fresh"), enable("ModB")],
    )
    .expect("staged");
    assert_eq!(both.folders.len(), 1);
    assert_eq!(both.changed().count(), 1, "only qt-config.ini changes");

    let before = fs::read_to_string(config(&home)).unwrap();
    let refused = stage(&adapter, GAME, source.path(), &[enable("Nowhere")])
        .err()
        .expect("refused");
    assert!(
        matches!(&refused, AdapterError::ContentNotFound { game, name, .. } if game == GAME && name == "Nowhere"),
        "{refused:?}"
    );
    assert!(refused.to_string().contains("Nowhere"));
    assert_eq!(fs::read_to_string(config(&home)).unwrap(), before);
}

#[test]
fn a_moved_load_directory_is_followed_and_an_empty_one_or_one_eden_ignores_is_the_default() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let source = files(&[("Mod/a.txt", "1")]);
    let destination = |adapter: &EdenAdapter| {
        stage(adapter, GAME, source.path(), &[place("Mod")])
            .expect("staged")
            .folders[0]
            .destination
            .clone()
    };
    let default = home
        .path()
        .join(".local/share/eden/load")
        .join(GAME)
        .join("Mod");
    assert_eq!(destination(&adapter), default, "an empty key");

    let text = fs::read_to_string(config(&home)).unwrap();
    let moved = home.path().join("elsewhere/mods");
    let set = |default_flag: &str, value: &str| {
        fs::write(
            config(&home),
            text.replace(
                "load_directory\\default=true\nload_directory=\n",
                &format!("load_directory\\default={default_flag}\nload_directory={value}\n"),
            ),
        )
        .unwrap();
    };
    set("false", &moved.display().to_string());
    assert_eq!(destination(&adapter), moved.join(GAME).join("Mod"));

    set("true", &moved.display().to_string());
    assert_eq!(
        destination(&adapter),
        default,
        "Eden ignores a value marked default"
    );

    fs::write(
        config(&home),
        text.replace("load_directory\\default=true\nload_directory=\n", ""),
    )
    .unwrap();
    assert_eq!(destination(&adapter), default, "no key");
}

#[test]
fn the_data_folder_follows_xdg_data_home_when_it_is_absolute() {
    let home = Home::from_fixture("eden-native");
    let elsewhere = home.path().join("data-home");
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        env: [(
            "XDG_DATA_HOME".to_owned(),
            elsewhere.clone().into_os_string(),
        )]
        .into(),
        ..Host::at(home.path())
    };
    let source = files(&[("Mod/a.txt", "1")]);

    let staged = stage(
        &EdenAdapter::new("eden", host),
        GAME,
        source.path(),
        &[place("Mod")],
    )
    .expect("staged");

    assert_eq!(
        staged.folders[0].destination,
        elsewhere.join("eden/load").join(GAME).join("Mod")
    );
}

#[test]
fn a_config_that_cannot_be_read_is_not_taken_for_one_without_a_load_directory() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    fs::write(config(&home), b"\xff\xfe not utf-8").unwrap();
    let source = files(&[("Mod/a.txt", "1")]);

    let err = stage(&adapter, GAME, source.path(), &[place("Mod")])
        .err()
        .expect("refused");

    assert!(matches!(err, AdapterError::Io { .. }), "{err:?}");
}
