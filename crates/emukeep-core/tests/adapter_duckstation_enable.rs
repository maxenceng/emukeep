//! Turning patches and cheats on by name in a game's settings, for what the game's `.cht` files
//! have and for what DuckStation ships.

mod support;

use std::fs;

use emukeep_core::adapters::codec::{self, Format};
use emukeep_core::adapters::{AdapterError, OpenFile};
use emukeep_core::intent::{Content, NativeKey, Value};
use support::duckstation::{
    GAME, enable, files, native, place, refusal, root, settings, stage_all, stage_run,
};
use support::homes::Home;

fn names(text: &str, section: &str) -> Vec<String> {
    let mut current = "";
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name;
        } else if current == section
            && let Some(value) = line.strip_prefix("Enable = ")
        {
            found.push(value.to_owned());
        }
    }
    found
}

#[test]
fn a_patch_duckstation_ships_is_enabled_under_patches_and_cheats_stay_off() {
    let home = Home::from_fixture("duckstation-native");
    let none = files(&[]);

    let staged = stage_all(&native(&home), GAME, none.path(), &[enable("60 FPS")]).expect("staged");

    let text = settings(&staged);
    assert_eq!(names(text, "Patches"), ["60 FPS"]);
    assert!(!text.contains("EnableCheats"), "{text}");
    assert!(
        text.contains("ResolutionScale = 4"),
        "the rest stays: {text}"
    );
}

#[test]
fn a_cheat_duckstation_ships_is_enabled_under_cheats_and_turns_cheats_on_for_the_game() {
    let home = Home::from_fixture("duckstation-native");
    let none = files(&[]);

    let staged = stage_all(
        &native(&home),
        GAME,
        none.path(),
        &[enable("Infinite Health")],
    )
    .expect("staged");

    let text = settings(&staged);
    assert_eq!(names(text, "Cheats"), ["Infinite Health"]);
    assert!(names(text, "Patches").is_empty(), "{text}");
    assert!(text.contains("EnableCheats = true"), "{text}");
}

#[test]
fn enabling_twice_changes_nothing_the_second_time() {
    let home = Home::from_fixture("duckstation-native");
    let none = files(&[]);
    let adapter = native(&home);

    let once = stage_all(&adapter, GAME, none.path(), &[enable("Infinite Health")]).expect("once");
    let twice = stage_all(
        &adapter,
        GAME,
        none.path(),
        &[enable("Infinite Health"), enable("Infinite Health")],
    )
    .expect("twice");

    assert_eq!(settings(&once), settings(&twice));
}

#[test]
fn a_name_in_a_file_that_is_placed_counts_before_it_is_on_disk() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[
        ("a/patch.cht", "[Mine]\n80010000 0001\n"),
        ("a/cheats/cheat.cht", "[Mine Too]\n80010000 0002\n"),
    ]);

    let staged = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[
            place("a/patch.cht"),
            place("a/cheats/cheat.cht"),
            enable("Mine"),
            enable("Mine Too"),
        ],
    )
    .expect("staged");

    assert_eq!(names(settings(&staged), "Patches"), ["Mine"]);
    assert_eq!(names(settings(&staged), "Cheats"), ["Mine Too"]);
}

#[test]
fn a_name_in_a_file_on_disk_counts_whatever_follows_the_serial_in_its_name() {
    let home = Home::from_fixture("duckstation-native");
    for (folder, file, text) in [
        (
            "patches",
            "SLUS-00594_ABCDEF.cht",
            "[Hashed]\n80010000 0001\n",
        ),
        ("cheats", "SLUS-00594-mine.cht", "[Mine]\n80010000 0001\n"),
        ("cheats", "SLUS-00595.cht", "[Other Game]\n80010000 0001\n"),
    ] {
        fs::create_dir_all(root(&home).join(folder)).expect("create the folder");
        fs::write(root(&home).join(folder).join(file), text).expect("write");
    }
    let none = files(&[]);
    let adapter = native(&home);

    let staged = stage_all(
        &adapter,
        GAME,
        none.path(),
        &[enable("Hashed"), enable("Mine")],
    )
    .expect("staged");
    assert_eq!(names(settings(&staged), "Patches"), ["Hashed"]);
    assert_eq!(names(settings(&staged), "Cheats"), ["Mine"]);

    let other = refusal(stage_all(
        &adapter,
        GAME,
        none.path(),
        &[enable("Other Game")],
    ));
    assert!(
        matches!(other, AdapterError::ContentNotFound { .. }),
        "{other}"
    );
}

#[test]
fn a_name_that_is_a_patch_and_a_cheat_is_a_patch() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[("cheats/x.cht", "[60 FPS]\n80010000 0001\n")]);

    let staged = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("cheats/x.cht"), enable("60 FPS")],
    )
    .expect("staged");

    assert_eq!(names(settings(&staged), "Patches"), ["60 FPS"]);
    assert!(names(settings(&staged), "Cheats").is_empty());
}

#[test]
fn an_unknown_name_is_refused_with_nothing_written() {
    let home = Home::from_fixture("duckstation-native");
    let none = files(&[]);

    let refused = refusal(stage_all(
        &native(&home),
        GAME,
        none.path(),
        &[enable("Infinite Health"), enable("No Such Code")],
    ));

    assert!(
        matches!(refused, AdapterError::ContentNotFound { .. }),
        "{refused}"
    );
    assert!(refused.to_string().contains("No Such Code"), "{refused}");
    let on_disk =
        fs::read_to_string(root(&home).join("gamesettings/SLUS-00594.ini")).expect("read");
    assert!(!on_disk.contains("Enable"), "{on_disk}");
}

#[test]
fn a_code_the_player_starts_by_hand_is_not_one_to_enable() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[("x.cht", "[By Hand]\nActivation = Manual\n80010000 0001\n")]);

    let refused = refusal(stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("x.cht"), enable("By Hand")],
    ));

    assert!(
        matches!(refused, AdapterError::ContentNotFound { .. }),
        "{refused}"
    );
}

#[test]
fn a_name_with_a_comment_character_is_written_in_quotes_and_found_once() {
    let home = Home::from_fixture("duckstation-native");
    let source = files(&[("x.cht", "[Fix #2; really]\n80010000 0001\n")]);
    let adapter = native(&home);

    let staged = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[
            place("x.cht"),
            enable("Fix #2; really"),
            enable("Fix #2; really"),
        ],
    )
    .expect("staged");

    assert!(
        settings(&staged).contains("Enable = \"Fix #2; really\""),
        "{}",
        settings(&staged)
    );
    assert_eq!(settings(&staged).matches("Enable").count(), 1);
}

#[test]
fn bundled_cheats_are_not_looked_up_when_the_game_turns_the_database_off() {
    let home = Home::from_fixture("duckstation-native");
    let path = root(&home).join("gamesettings/SLUS-00594.ini");
    let text = fs::read_to_string(&path).expect("read");
    fs::write(
        &path,
        format!("{text}\n[Cheats]\nLoadCheatsFromDatabase = false\n"),
    )
    .expect("write");
    let none = files(&[]);
    let adapter = native(&home);

    let refused = refusal(stage_all(
        &adapter,
        GAME,
        none.path(),
        &[enable("Infinite Health")],
    ));
    assert!(
        matches!(refused, AdapterError::ContentNotFound { .. }),
        "{refused}"
    );

    // The patches are always read from what is shipped.
    let patch = stage_all(&adapter, GAME, none.path(), &[enable("60 FPS")]).expect("staged");
    assert_eq!(names(settings(&patch), "Patches"), ["60 FPS"]);
}

#[test]
fn shipped_content_that_cannot_be_read_is_said_so_and_not_called_unknown() {
    let home = Home::from_fixture("duckstation-native");
    fs::write(
        home.path().join("usr/bin/resources/cheats.zip"),
        "not a zip",
    )
    .expect("write");
    let none = files(&[]);
    let adapter = native(&home);

    let refused = refusal(stage_all(
        &adapter,
        GAME,
        none.path(),
        &[enable("Infinite Health")],
    ));
    assert!(
        matches!(refused, AdapterError::ShippedContentUnreadable { .. }),
        "{refused}"
    );

    // What is found before the unreadable file is read is still found.
    let patch = stage_all(&adapter, GAME, none.path(), &[enable("60 FPS")]).expect("staged");
    assert_eq!(names(settings(&patch), "Patches"), ["60 FPS"]);
}

#[test]
fn shipped_patches_that_cannot_be_read_do_not_let_a_name_be_taken_for_a_cheat() {
    let home = Home::from_fixture("duckstation-native");
    fs::write(
        home.path().join("usr/bin/resources/patches.zip"),
        "not a zip",
    )
    .expect("write");
    let none = files(&[]);

    let refused = refusal(stage_all(
        &native(&home),
        GAME,
        none.path(),
        &[enable("Infinite Health")],
    ));
    assert!(
        matches!(refused, AdapterError::ShippedContentUnreadable { .. }),
        "{refused}"
    );
}

#[test]
fn the_cheats_folder_is_the_moved_one() {
    let home = Home::from_fixture("duckstation-native");
    let ini = root(&home).join("settings.ini");
    let text = fs::read_to_string(&ini).expect("read");
    fs::write(&ini, text.replace("Cheats = cheats", "Cheats = my-cheats")).expect("write");
    fs::create_dir_all(root(&home).join("my-cheats")).expect("create");
    fs::write(
        root(&home).join("my-cheats/SLUS-00594.cht"),
        "[Moved]\n80010000 0001\n",
    )
    .expect("write");
    let none = files(&[]);

    let staged = stage_all(&native(&home), GAME, none.path(), &[enable("Moved")]).expect("staged");

    assert_eq!(names(settings(&staged), "Cheats"), ["Moved"]);
}

#[test]
fn enabling_for_a_later_disc_is_refused_since_its_settings_are_the_first_discs() {
    let home = Home::from_fixture("duckstation-native");
    let none = files(&[]);

    let refused = refusal(stage_all(
        &native(&home),
        "SCUS-94164",
        none.path(),
        &[enable("Widescreen")],
    ));

    assert!(
        matches!(refused, AdapterError::LaterDisc { .. }),
        "{refused}"
    );
    assert!(!root(&home).join("gamesettings/SCUS-94164.ini").exists());
}

/// `settings.ini` of the fixture, staged with `[Cheats] LoadCheatsFromDatabase` set to `value`
/// as the run's native entries would leave it.
fn staged_config(home: &Home, value: bool) -> OpenFile {
    let path = root(home).join("settings.ini");
    let text = fs::read_to_string(&path).expect("read");
    let mut file = OpenFile {
        path,
        original: text.clone(),
        codec: codec::open(Format::Ini, "settings.ini", &text).expect("opens"),
    };
    file.codec
        .set(
            &NativeKey::new("settings.ini", Some("Cheats"), "LoadCheatsFromDatabase"),
            &Value::Boolean(value),
        )
        .expect("set");
    file
}

#[test]
fn the_database_is_judged_by_the_settings_ini_the_same_run_writes() {
    let home = Home::from_fixture("duckstation-native");
    let none = files(&[]);
    let adapter = native(&home);
    let cheat: &[Content] = &[enable("Infinite Health")];

    // The run turns the database off: the bundled cheat is not one DuckStation would load.
    let off = [staged_config(&home, false)];
    let Err(refused) = stage_run(&adapter, &off, &[(GAME, &[], cheat)], none.path()) else {
        panic!("not refused");
    };
    assert!(
        matches!(refused, AdapterError::ContentNotFound { .. }),
        "{refused}"
    );

    // The disk says off, and the run turns it back on.
    let ini = root(&home).join("settings.ini");
    let text = fs::read_to_string(&ini).expect("read");
    fs::write(
        &ini,
        format!("{text}\n[Cheats]\nLoadCheatsFromDatabase = false\n"),
    )
    .expect("write");
    assert!(stage_all(&adapter, GAME, none.path(), cheat).is_err());
    let on = [staged_config(&home, true)];
    let staged = stage_run(&adapter, &on, &[(GAME, &[], cheat)], none.path()).expect("staged");
    assert_eq!(names(settings(&staged[0].1), "Cheats"), ["Infinite Health"]);
}
