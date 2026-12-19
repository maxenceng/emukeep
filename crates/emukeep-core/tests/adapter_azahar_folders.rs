//! Azahar's mods and textures for a game: a folder placed whole, and the warning for textures
//! that stay off.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{Adapter, AdapterError, GameFiles};
use emukeep_core::intent::Value;
use support::azahar::{GAME, data, native, save, stage, stage_with};
use support::duckstation::{files, place};
use support::homes::Home;

fn mods(home: &Home, game: &str) -> PathBuf {
    data(home).join("load/mods").join(game)
}

fn textures(home: &Home, game: &str) -> PathBuf {
    data(home).join("load/textures").join(game)
}

#[test]
fn a_folder_under_mods_is_placed_as_the_games_mod_folder_holding_exactly_what_it_holds() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[
        ("mods/Fresh/exefs/code.bin", "code"),
        ("mods/Fresh/romfs/data.bin", "data"),
    ]);

    let staged =
        stage(&native(&home), GAME, source.path(), &[place("mods/Fresh")]).expect("staged");
    assert!(
        mods(&home, GAME).join("romfs/data.txt").exists(),
        "staging writes nothing"
    );
    save(&staged);

    let placed = mods(&home, GAME);
    assert_eq!(
        fs::read_to_string(placed.join("exefs/code.bin")).unwrap(),
        "code"
    );
    assert_eq!(
        fs::read_to_string(placed.join("romfs/data.bin")).unwrap(),
        "data"
    );
    assert!(
        !placed.join("romfs/data.txt").exists(),
        "what was there is replaced whole"
    );
    assert!(
        mods(&home, "00040000001B5000")
            .join("romfs/data.txt")
            .exists(),
        "another game's mods are not touched"
    );
}

#[test]
fn a_folder_under_textures_is_placed_as_the_games_texture_folder() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("textures/Pack/tex1_64x64_1111111111111111_9.png", "png")]);

    save(
        &stage_with(
            &native(&home),
            GAME,
            &[("Utility", "custom_textures", Value::Boolean(true))],
            source.path(),
            &[place("textures/Pack")],
        )
        .expect("staged"),
    );

    let placed = textures(&home, GAME);
    assert_eq!(fs::read_dir(&placed).unwrap().count(), 1);
    assert!(placed.join("tex1_64x64_1111111111111111_9.png").exists());
}

#[test]
fn an_identical_folder_is_left_untouched_and_a_different_one_is_replaced() {
    let home = Home::from_fixture("azahar-native");
    let same = files(&[("mods/A/romfs/data.txt", "mod file\n")]);

    let staged = stage(&native(&home), GAME, same.path(), &[place("mods/A")]).expect("staged");
    assert!(staged.folders.is_empty(), "nothing to place");
    assert_eq!(staged.changed().count(), 0);

    fs::write(mods(&home, GAME).join("stale.txt"), "not in files").unwrap();
    let staged = stage(&native(&home), GAME, same.path(), &[place("mods/A")]).expect("staged");
    assert_eq!(staged.folders.len(), 1);
    save(&staged);
    assert!(!mods(&home, GAME).join("stale.txt").exists());
}

#[test]
fn a_symlink_at_the_destination_is_replaced_and_never_written_through() {
    let home = Home::from_fixture("azahar-native");
    let elsewhere = home.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("keep.txt"), "mine").unwrap();
    let game = "00040000001B5001";
    symlink(&elsewhere, mods(&home, game)).unwrap();
    let source = files(&[("mods/New/new.txt", "new")]);

    save(&stage(&native(&home), game, source.path(), &[place("mods/New")]).expect("staged"));

    let placed = mods(&home, game);
    assert!(
        !fs::symlink_metadata(&placed)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(placed.join("new.txt")).unwrap(), "new");
    assert_eq!(
        fs::read_to_string(elsewhere.join("keep.txt")).unwrap(),
        "mine"
    );
    assert!(!elsewhere.join("new.txt").exists());
}

#[test]
fn two_different_folders_of_one_kind_are_refused_naming_both_and_one_of_each_kind_is_fine() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[
        ("mods/One/a.txt", "1"),
        ("mods/Two/a.txt", "2"),
        ("mods/Same/a.txt", "1"),
        ("textures/Pack/t.png", "t"),
    ]);
    let adapter = native(&home);

    let err = stage(
        &adapter,
        GAME,
        source.path(),
        &[place("mods/One"), place("mods/Two")],
    )
    .err()
    .expect("refused");
    assert!(
        matches!(err, AdapterError::ContentConflict { ref game, .. } if game == GAME),
        "{err}"
    );
    let text = err.to_string();
    assert!(
        text.contains("mods/One") && text.contains("mods/Two"),
        "{text}"
    );

    assert!(
        stage(
            &adapter,
            GAME,
            source.path(),
            &[place("mods/One"), place("mods/Same")]
        )
        .is_ok()
    );
    assert!(
        stage(
            &adapter,
            GAME,
            source.path(),
            &[place("mods/One"), place("textures/Pack")]
        )
        .is_ok()
    );
}

#[test]
fn two_different_folders_are_refused_even_when_the_first_is_already_there() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[
        ("mods/A/romfs/data.txt", "mod file\n"),
        ("mods/B/other.txt", "other"),
    ]);

    let err = stage(
        &native(&home),
        GAME,
        source.path(),
        &[place("mods/A"), place("mods/B")],
    )
    .err()
    .expect("refused");

    assert!(err.to_string().contains("mods/B"), "{err}");
}

#[test]
fn a_folder_under_any_other_parent_or_that_is_a_file_is_refused() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[
        ("misc/Pack/a.txt", "x"),
        ("Pack/a.txt", "x"),
        ("mods/file.bin", "x"),
    ]);
    let adapter = native(&home);

    let other = stage(&adapter, GAME, source.path(), &[place("misc/Pack")])
        .err()
        .expect("refused");
    assert!(other.to_string().contains("misc/Pack"), "{other}");
    assert!(other.to_string().contains("mods or textures"), "{other}");
    let top = stage(&adapter, GAME, source.path(), &[place("Pack")])
        .err()
        .expect("refused");
    assert!(top.to_string().contains("mods or textures"), "{top}");
    let file = stage(&adapter, GAME, source.path(), &[place("mods/file.bin")]);
    assert!(file.is_err(), "a file that is not .txt is no cheat file");
}

fn warnings_of(files: &GameFiles) -> &[String] {
    &files.warnings
}

#[test]
fn textures_that_stay_off_are_placed_with_a_warning_naming_the_entry_to_add() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("textures/Pack/t.png", "t")]);

    // The fixture's global `custom_textures` is false and the game follows it.
    let staged = stage(
        &native(&home),
        GAME,
        source.path(),
        &[place("textures/Pack")],
    )
    .expect("staged");

    assert_eq!(staged.folders.len(), 1, "placed all the same");
    let warnings = warnings_of(&staged);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(GAME), "{warnings:?}");
    assert!(
        warnings[0].contains("custom_textures = true"),
        "{warnings:?}"
    );
    assert!(warnings[0].contains("Utility"), "{warnings:?}");
}

#[test]
fn textures_are_not_warned_about_when_the_game_or_the_global_config_turns_them_on() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("textures/Pack/t.png", "t")]);

    let own = stage_with(
        &native(&home),
        GAME,
        &[("Utility", "custom_textures", Value::Boolean(true))],
        source.path(),
        &[place("textures/Pack")],
    )
    .expect("staged");
    assert!(own.warnings.is_empty(), "{:?}", own.warnings);

    let config = home.path().join(".config/azahar-emu/qt-config.ini");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        text.replace(
            "custom_textures=false\ncustom_textures\\default=true",
            "custom_textures=true\ncustom_textures\\default=false",
        ),
    )
    .unwrap();
    let global = stage(
        &native(&home),
        GAME,
        source.path(),
        &[place("textures/Pack")],
    )
    .expect("staged");
    assert!(global.warnings.is_empty(), "{:?}", global.warnings);
}

#[test]
fn a_game_that_turns_textures_off_beside_a_global_on_is_warned() {
    let home = Home::from_fixture("azahar-native");
    let config = home.path().join(".config/azahar-emu/qt-config.ini");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        text.replace(
            "custom_textures=false\ncustom_textures\\default=true",
            "custom_textures=true\ncustom_textures\\default=false",
        ),
    )
    .unwrap();
    let source = files(&[("textures/Pack/t.png", "t")]);

    let staged = stage_with(
        &native(&home),
        GAME,
        &[("Utility", "custom_textures", Value::Boolean(false))],
        source.path(),
        &[place("textures/Pack")],
    )
    .expect("staged");

    let warnings = &staged.warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains(&format!("[game.{GAME}.\"custom.ini\".Utility]"))
            && !warnings[0].contains("qt-config.ini"),
        "the global setting is on already, so it is not the one to change: {warnings:?}"
    );
}

#[test]
fn a_number_turns_textures_on_or_off_as_qt_reads_it() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("textures/Pack/t.png", "t")]);
    for (number, warned) in [(1, 0), (0, 1)] {
        let staged = stage_with(
            &native(&home),
            GAME,
            &[("Utility", "custom_textures", Value::Integer(number))],
            source.path(),
            &[place("textures/Pack")],
        )
        .expect("staged");
        assert_eq!(staged.warnings.len(), warned, "{number}");
    }
}

#[test]
fn mods_are_never_warned_about() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("mods/Fresh/a.txt", "x")]);

    let staged =
        stage(&native(&home), GAME, source.path(), &[place("mods/Fresh")]).expect("staged");

    assert!(staged.warnings.is_empty());
}

#[test]
fn content_without_a_game_is_refused() {
    let home = Home::from_fixture("azahar-native");
    let adapter = native(&home);

    let err = adapter
        .content_destination(Path::new("/files"), Path::new("a.txt"))
        .expect_err("refused");
    assert!(err.to_string().contains("content without a game"), "{err}");
}
