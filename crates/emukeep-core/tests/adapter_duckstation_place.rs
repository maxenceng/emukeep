//! Placing `.cht` files from `files/` for a game, in the patches or the cheats folder.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, AdapterError};
use support::duckstation::{
    FILE, GAME, files, native, place, refusal, root, save, settings, stage_all,
};
use support::homes::Home;

const CHT: &str = "[60 FPS]\n8001FF00 0002\n\n[Skip Logos]\n80010000 0000\n";

#[test]
fn a_placed_file_is_written_as_the_games_cht_in_the_patches_folder() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[("duckstation/fps.cht", CHT)]);

    let staged = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("duckstation/fps.cht")],
    )
    .expect("staged");

    let destination = root(&home).join("patches/SLUS-00594.cht");
    assert!(!destination.exists(), "staging writes nothing");
    assert_eq!(staged.beside.len(), 1);
    assert_eq!(staged.beside[0].path, destination);
    assert_eq!(staged.beside[0].codec.render(), CHT);
    assert!(
        !staged.settings.changed(),
        "the settings are only touched by an enable"
    );
    save(&staged);
    assert_eq!(fs::read_to_string(destination).expect("created"), CHT);
}

#[test]
fn a_file_whose_parent_folder_is_cheats_goes_to_the_cheats_folder() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[
        ("duckstation/cheats/infinite.cht", CHT),
        ("duckstation/cheatsheet/other.cht", CHT),
        ("cheats/duckstation/top.cht", CHT),
    ]);
    let adapter = native(&home);
    let at = |relative: &str| {
        stage_all(&adapter, GAME, source.path(), &[place(relative)])
            .expect("staged")
            .beside[0]
            .path
            .clone()
    };

    assert_eq!(
        at("duckstation/cheats/infinite.cht"),
        root(&home).join("cheats/SLUS-00594.cht")
    );
    // Only the immediate parent counts, and only by that exact name.
    assert_eq!(
        at("duckstation/cheatsheet/other.cht"),
        root(&home).join("patches/SLUS-00594.cht")
    );
    assert_eq!(
        at("cheats/duckstation/top.cht"),
        root(&home).join("patches/SLUS-00594.cht")
    );
}

#[test]
fn an_identical_file_is_left_untouched_and_a_different_one_is_replaced() {
    let home = Home::from_fixture("duckstation-native");
    let destination = root(&home).join("patches/SLUS-00594.cht");
    fs::create_dir_all(destination.parent().expect("a parent")).expect("create the folder");
    fs::write(&destination, CHT).expect("write the game's file");
    let source = files(&[("same.cht", CHT), ("other.cht", "[New]\n80010000 0001\n")]);
    let adapter = native(&home);

    let same = stage_all(&adapter, GAME, source.path(), &[place("same.cht")]).expect("staged");
    assert_eq!(same.changed().count(), 0, "nothing to write");

    let other = stage_all(&adapter, GAME, source.path(), &[place("other.cht")]).expect("staged");
    save(&other);
    assert_eq!(
        fs::read_to_string(&destination).expect("read"),
        "[New]\n80010000 0001\n",
        "the intent's file is the game's, not merged"
    );
}

#[test]
fn a_file_of_the_same_game_with_a_hash_in_its_name_is_never_touched() {
    let home = Home::from_fixture("duckstation-native");
    let folder = root(&home).join("patches");
    fs::create_dir_all(&folder).expect("create the folder");
    let hashed = folder.join("SLUS-00594_0123456789ABCDEF.cht");
    fs::write(&hashed, "[Mine]\n80010000 0009\n").expect("write the hashed file");
    let source = files(&[("fps.cht", CHT)]);

    let staged =
        stage_all(&native(&home), GAME, source.path(), &[place("fps.cht")]).expect("staged");
    save(&staged);

    assert_eq!(
        fs::read_to_string(hashed).expect("read"),
        "[Mine]\n80010000 0009\n"
    );
    assert_eq!(
        fs::read_to_string(folder.join("SLUS-00594.cht")).expect("read"),
        CHT
    );
}

#[test]
fn two_different_files_for_one_destination_are_refused_and_identical_ones_are_not() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[
        ("a/one.cht", CHT),
        ("b/two.cht", "[Other]\n80010000 0001\n"),
        ("c/three.cht", CHT),
        ("a/cheats/four.cht", "[Cheaty]\n80010000 0002\n"),
    ]);
    let adapter = native(&home);

    let conflict = refusal(stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("a/one.cht"), place("b/two.cht")],
    ));
    assert!(
        matches!(conflict, AdapterError::ContentConflict { .. }),
        "{conflict}"
    );
    assert!(conflict.to_string().contains("two.cht"), "{conflict}");

    let same = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("a/one.cht"), place("c/three.cht")],
    )
    .expect("one file twice is one file");
    assert_eq!(same.beside.len(), 1);

    let apart = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("a/one.cht"), place("a/cheats/four.cht")],
    )
    .expect("patches and cheats are separate destinations");
    assert_eq!(apart.beside.len(), 2);
}

#[test]
fn patches_and_cheats_in_one_moved_folder_are_one_destination() {
    let home = Home::from_fixture("duckstation-native");
    let ini = root(&home).join("settings.ini");
    let text = fs::read_to_string(&ini).expect("read");
    fs::write(&ini, text.replace("Cheats = cheats", "Cheats = patches")).expect("write");
    let source = files(&[
        ("a/one.cht", CHT),
        ("a/cheats/two.cht", "[X]\n80010000 0001\n"),
    ]);

    let conflict = refusal(stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("a/one.cht"), place("a/cheats/two.cht")],
    ));

    assert!(
        matches!(conflict, AdapterError::ContentConflict { .. }),
        "{conflict}"
    );
}

#[test]
fn a_cht_for_no_game_is_refused() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let source = files(&[("fps.cht", CHT)]);

    let refused = adapter
        .place_content(source.path(), std::path::Path::new("fps.cht"))
        .expect_err("a .cht is named after its game");

    assert!(matches!(refused, AdapterError::Unsupported(_)), "{refused}");
}

#[test]
fn another_kind_of_file_and_a_path_outside_files_are_refused() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[("fps.pnach", CHT), ("fps.CHT", CHT), ("fps.cht", CHT)]);
    let adapter = native(&home);

    let pnach = refusal(stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("fps.pnach")],
    ));
    assert!(matches!(pnach, AdapterError::Unsupported(_)), "{pnach}");
    let outside = refusal(stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("../fps.cht")],
    ));
    assert!(matches!(outside, AdapterError::Io { .. }), "{outside}");
    // The extension is the intent's: its case does not matter for what is placed.
    assert!(stage_all(&adapter, GAME, source.path(), &[place("fps.CHT")]).is_ok());
}

#[test]
fn moved_patches_and_cheats_folders_are_followed_relative_or_absolute_and_empty_means_default() {
    let home = Home::from_fixture("duckstation-native");
    let elsewhere = home.path().join("elsewhere");
    let ini = root(&home).join("settings.ini");
    let text = fs::read_to_string(&ini).expect("read");
    fs::write(
        &ini,
        text.replace(
            "Cheats = cheats\n",
            &format!("Cheats = {}\nPatches = my-patches\n", elsewhere.display()),
        ),
    )
    .expect("write");
    let source = files(&[("a/one.cht", CHT), ("a/cheats/two.cht", CHT)]);
    let adapter = native(&home);
    let at = |relative: &str| {
        stage_all(&adapter, GAME, source.path(), &[place(relative)])
            .expect("staged")
            .beside[0]
            .path
            .clone()
    };

    assert_eq!(
        at("a/one.cht"),
        root(&home).join("my-patches/SLUS-00594.cht")
    );
    assert_eq!(at("a/cheats/two.cht"), elsewhere.join("SLUS-00594.cht"));

    let text = fs::read_to_string(&ini).expect("read");
    fs::write(&ini, text.replace("Patches = my-patches", "Patches =")).expect("write");
    assert_eq!(at("a/one.cht"), root(&home).join("patches/SLUS-00594.cht"));
}

#[test]
fn a_cht_is_placed_for_a_later_disc_since_duckstation_reads_it_by_the_running_discs_serial() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let source = files(&[("fps.cht", CHT)]);
    // The caller has no settings to edit for a later disc, so its settings are an empty file.
    let settings_file = emukeep_core::adapters::OpenFile {
        path: root(&home).join("gamesettings/SCUS-94164.ini"),
        original: String::new(),
        codec: emukeep_core::adapters::codec::open(
            emukeep_core::adapters::codec::Format::Ini,
            FILE,
            "",
        )
        .expect("opens"),
    };
    let mut game = emukeep_core::adapters::GameFiles::new(settings_file);

    adapter
        .stage_content(
            install,
            "SCUS-94164",
            &mut game,
            source.path(),
            &place("fps.cht"),
        )
        .expect("accepted");

    assert_eq!(
        game.beside[0].path,
        root(&home).join("patches/SCUS-94164.cht")
    );
    assert_eq!(settings(&game), "");
}
