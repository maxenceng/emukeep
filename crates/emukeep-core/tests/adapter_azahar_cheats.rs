//! Azahar's cheat file for a game: placed from `files/` and turned on by name.

mod support;

use std::fs;
use std::path::Path;

use emukeep_core::adapters::AdapterError;
use support::azahar::{GAME, cheats, data, native, save, stage};
use support::duckstation::{enable, files, place};
use support::homes::Home;

const CHEATS: &str =
    "[Infinite health]\n*Keeps the hearts full\n00000000 00000000\n\n[Fly]\n11111111 22222222\n";

#[test]
fn a_txt_file_is_placed_as_the_cheat_file_of_the_game_with_no_cheat_on() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[(
        "cheats/anything.txt",
        "[Fly]\n*citra_enabled\n11111111 22222222\n",
    )]);

    let staged = stage(
        &native(&home),
        GAME,
        source.path(),
        &[place("cheats/anything.txt")],
    )
    .expect("staged");
    let before = fs::read_to_string(cheats(&home)).unwrap();
    save(&staged);

    let placed = fs::read_to_string(cheats(&home)).unwrap();
    assert_ne!(placed, before, "a different file replaces it");
    assert_eq!(
        placed, "[Fly]\n11111111 22222222\n",
        "the intent decides what is on"
    );
}

#[test]
fn a_cheat_file_for_a_game_with_none_is_created_in_the_cheats_folder() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("a.txt", CHEATS)]);
    let other = "00040000001B5000";

    save(&stage(&native(&home), other, source.path(), &[place("a.txt")]).expect("staged"));

    assert_eq!(
        fs::read_to_string(data(&home).join("cheats/00040000001B5000.txt")).unwrap(),
        CHEATS
    );
}

#[test]
fn placing_what_the_game_has_changes_nothing_and_a_switch_made_in_the_window_is_restored() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("a.txt", CHEATS)]);
    let adapter = native(&home);
    save(&stage(&adapter, GAME, source.path(), &[place("a.txt")]).expect("staged"));
    let intended = fs::read_to_string(cheats(&home)).unwrap();

    let again = stage(&adapter, GAME, source.path(), &[place("a.txt")]).expect("staged");
    assert_eq!(again.changed().count(), 0);

    // Azahar's window turns a cheat on and rewrites the file.
    fs::write(cheats(&home), enable_text(&intended, "Fly")).unwrap();
    let restored = stage(&adapter, GAME, source.path(), &[place("a.txt")]).expect("staged");
    assert_eq!(restored.changed().count(), 1);
    save(&restored);
    assert_eq!(fs::read_to_string(cheats(&home)).unwrap(), intended);
}

fn enable_text(text: &str, cheat: &str) -> String {
    text.replace(
        &format!("[{cheat}]\n"),
        &format!("[{cheat}]\n*citra_enabled\n"),
    )
}

#[test]
fn two_different_files_for_one_game_are_refused_and_the_same_one_twice_is_not() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[
        ("a.txt", "[A]\n1\n"),
        ("b.txt", "[B]\n2\n"),
        ("c.txt", "[A]\n1\n"),
    ]);
    let adapter = native(&home);

    let err = stage(
        &adapter,
        GAME,
        source.path(),
        &[place("a.txt"), place("b.txt")],
    )
    .err()
    .expect("refused");
    assert!(
        matches!(err, AdapterError::ContentConflict { ref game, .. } if game == GAME),
        "{err}"
    );
    assert!(
        stage(
            &adapter,
            GAME,
            source.path(),
            &[place("a.txt"), place("c.txt")]
        )
        .is_ok()
    );
}

#[test]
fn a_file_that_is_not_txt_climbs_out_of_files_or_is_not_there_is_refused() {
    let home = Home::from_fixture("azahar-native");
    let root = files(&[("files/a.pnach", "[A]\n1\n"), ("a.txt", CHEATS)]);
    let source = root.path().join("files");
    let adapter = native(&home);

    for (content, reason) in [
        ("a.pnach", "not a .txt cheat file"),
        ("../a.txt", "inside files/"),
        ("mods/Mistyped", "mods/Mistyped: is not in files/"),
    ] {
        let err = stage(&adapter, GAME, &source, &[place(content)])
            .err()
            .expect(content);
        assert!(err.to_string().contains(reason), "{err}");
    }
}

#[test]
fn enabling_a_cheat_adds_the_marker_to_the_file_already_there_and_leaves_the_others() {
    let home = Home::from_fixture("azahar-native");
    let before = fs::read_to_string(cheats(&home)).unwrap();

    let staged = stage(
        &native(&home),
        GAME,
        Path::new("/nonexistent"),
        &[enable("Infinite health")],
    )
    .expect("staged");
    save(&staged);

    assert_eq!(
        fs::read_to_string(cheats(&home)).unwrap(),
        before.replace("[Infinite health]\n", "[Infinite health]\n*citra_enabled\n")
    );
}

#[test]
fn enabling_a_cheat_in_a_linked_file_edits_what_the_link_points_at() {
    let home = Home::from_fixture("azahar-native");
    let target = home.path().join("elsewhere.txt");
    fs::rename(cheats(&home), &target).unwrap();
    std::os::unix::fs::symlink(&target, cheats(&home)).unwrap();

    let staged = stage(
        &native(&home),
        GAME,
        Path::new("/nonexistent"),
        &[enable("Infinite health")],
    )
    .expect("staged");
    save(&staged);

    assert_eq!(fs::read_link(cheats(&home)).unwrap(), target);
    assert!(
        fs::read_to_string(&target)
            .unwrap()
            .contains("[Infinite health]\n*citra_enabled\n")
    );
}

#[test]
fn enabling_one_that_is_on_changes_nothing() {
    let home = Home::from_fixture("azahar-native");

    let staged = stage(
        &native(&home),
        GAME,
        Path::new("/nonexistent"),
        &[enable("Moon jump")],
    )
    .expect("staged");

    assert_eq!(staged.changed().count(), 0);
}

#[test]
fn a_cheat_may_be_enabled_in_the_file_the_same_run_places() {
    let home = Home::from_fixture("azahar-native");
    let source = files(&[("a.txt", CHEATS)]);

    let staged = stage(
        &native(&home),
        GAME,
        source.path(),
        &[place("a.txt"), enable("Fly")],
    )
    .expect("staged");
    save(&staged);

    assert_eq!(
        fs::read_to_string(cheats(&home)).unwrap(),
        enable_text(CHEATS, "Fly")
    );
}

#[test]
fn a_cheat_is_enabled_in_a_placed_file_that_replaces_one_that_is_not_utf_8() {
    let home = Home::from_fixture("azahar-native");
    fs::write(cheats(&home), b"[Caf\xe9]\n1\n").unwrap();
    let source = files(&[("a.txt", CHEATS)]);

    let staged = stage(
        &native(&home),
        GAME,
        source.path(),
        &[place("a.txt"), enable("Fly")],
    )
    .expect("staged");
    save(&staged);

    assert_eq!(
        fs::read_to_string(cheats(&home)).unwrap(),
        enable_text(CHEATS, "Fly")
    );
}

#[test]
fn a_name_the_games_file_does_not_hold_is_refused_naming_the_cheat_and_the_game() {
    let home = Home::from_fixture("azahar-native");
    let before = fs::read_to_string(cheats(&home)).unwrap();
    let adapter = native(&home);

    for (game, contents) in [
        (GAME, vec![enable("Teleport")]),
        // A game with no cheat file at all.
        ("00040000001B5000", vec![enable("Fly")]),
    ] {
        let err = stage(&adapter, game, Path::new("/nonexistent"), &contents)
            .err()
            .expect("refused");
        assert!(
            matches!(err, AdapterError::ContentNotFound { game: ref g, .. } if g == game),
            "{err}"
        );
        let text = err.to_string();
        assert!(text.contains(game), "{text}");
    }
    assert_eq!(fs::read_to_string(cheats(&home)).unwrap(), before);
    assert!(!data(&home).join("cheats/00040000001B5000.txt").exists());
}
