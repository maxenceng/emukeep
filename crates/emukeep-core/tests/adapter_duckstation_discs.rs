//! A later disc of a set has no settings file of its own: DuckStation reads the first disc's
//! for the whole set, unless that file asks for a separate one.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, AdapterError, DuckstationAdapter, GameFiles, Host};
use emukeep_core::intent::Value;
use support::duckstation::{RunGame, files, stage_run};
use support::homes::Home;

const FILE: &str = "GameSettings.ini";
/// The discs of a set of three in the fixture's `discsets.yaml`.
const FIRST: &str = "SCUS-94163";
const SECOND: &str = "SCUS-94164";
const THIRD: &str = "SCUS-94165";

fn native(home: &Home) -> DuckstationAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    DuckstationAdapter::new("duckstation", host)
}

fn games(home: &Home) -> PathBuf {
    home.path().join(".local/share/duckstation/gamesettings")
}

fn write_first_disc(home: &Home, text: &str) {
    fs::create_dir_all(games(home)).expect("create the folder");
    fs::write(games(home).join(format!("{FIRST}.ini")), text).expect("write the first disc");
}

/// Writes a setting on `game` in a run, as `apply` would, and returns the file it lands in.
fn open(home: &Home, game: &str) -> Result<PathBuf, AdapterError> {
    let games = run(
        home,
        &[(game, &[("GPU", "ResolutionScale", Value::Integer(2))], &[])],
    )?;
    Ok(games[0]
        .1
        .settings_file()
        .expect("one settings file")
        .path
        .clone())
}

fn run(home: &Home, games: &[RunGame<'_>]) -> Result<Vec<(String, GameFiles)>, AdapterError> {
    let none = files(&[]);
    stage_run(&native(home), &[], games, none.path())
}

#[test]
fn a_later_disc_is_refused_naming_the_first_discs_serial_and_nothing_is_written() {
    let home = Home::from_fixture("duckstation-native");
    let before = support::doctor::snapshot(home.path());

    for game in [SECOND, THIRD] {
        let refused = open(&home, game).expect_err(game);

        assert!(
            matches!(&refused, AdapterError::LaterDisc { first, game: found, .. } if first == FIRST && found == game),
            "{refused:?}"
        );
        let said = refused.to_string();
        assert!(
            said.contains(&format!("`{game}`")) && said.contains(FIRST),
            "{said}"
        );
    }

    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn the_first_disc_a_game_with_no_set_and_a_game_the_sets_do_not_list_open_their_own_files() {
    let home = Home::from_fixture("duckstation-native");
    for game in [FIRST, "SLUS-00594", "SCUS-94900"] {
        assert_eq!(
            open(&home, game).expect(game),
            games(&home).join(format!("{game}.ini"))
        );
    }
}

#[test]
fn a_later_disc_has_its_own_file_when_the_first_discs_file_asks_for_one() {
    for line in [
        "UseSeparateConfigForDiscSet = true",
        "UseSeparateConfigForDiscSet = Yes",
        "UseSeparateConfigForDiscSet = on # one file each",
        "UseSeparateConfigForDiscSet = 1",
    ] {
        let home = Home::from_fixture("duckstation-native");
        write_first_disc(
            &home,
            &format!("[GPU]\nResolutionScale = 4\n\n[Main]\n{line}\n"),
        );

        assert_eq!(
            open(&home, SECOND).unwrap_or_else(|err| panic!("{line}: {err}")),
            games(&home).join("SCUS-94164.ini"),
            "{line}"
        );
    }
}

#[test]
fn a_later_disc_is_still_refused_when_the_first_disc_does_not_ask_for_a_separate_file() {
    for text in [
        "[Main]\nUseSeparateConfigForDiscSet = false\n",
        "[Main]\nUseSeparateConfigForDiscSet = maybe\n",
        "[Main]\nUseSeparateConfigForDiscSet =\n",
        "[GPU]\nUseSeparateConfigForDiscSet = true\n",
        "[main]\nUseSeparateConfigForDiscSet = true\n",
        "[Main]\nuseseparateconfigfordiscset = true\n",
        "[Main]\n# UseSeparateConfigForDiscSet = true\n",
        "[GPU]\nResolutionScale = 4\n",
        "",
    ] {
        let home = Home::from_fixture("duckstation-native");
        write_first_disc(&home, text);

        let refused = open(&home, SECOND).expect_err(text);

        assert!(
            matches!(refused, AdapterError::LaterDisc { .. }),
            "{text:?}"
        );
    }
}

#[test]
fn a_later_discs_own_file_is_created_holding_only_what_is_written() {
    let home = Home::from_fixture("duckstation-native");
    write_first_disc(&home, "[Main]\nUseSeparateConfigForDiscSet = true\n");
    let adapter = native(&home);
    let install = &adapter.installs()[0];

    let mut open = adapter.open_game(install, SECOND, FILE).expect("opened");
    open.codec
        .set(
            &emukeep_core::intent::NativeKey::new(FILE, Some("GPU"), "ResolutionScale"),
            &emukeep_core::intent::Value::Integer(2),
        )
        .expect("set");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(games(&home).join("SCUS-94164.ini")).expect("created"),
        "[GPU]\nResolutionScale = 2\n"
    );
}

#[test]
fn the_first_discs_file_is_read_from_the_moved_gamesettings_folder() {
    let home = Home::from_fixture("duckstation-native");
    let ini = home.path().join(".local/share/duckstation/settings.ini");
    let text = fs::read_to_string(&ini).expect("read");
    fs::write(
        &ini,
        text.replace("GameSettings = gamesettings", "GameSettings = per-game"),
    )
    .expect("write");
    let moved = home.path().join(".local/share/duckstation/per-game");
    fs::create_dir_all(&moved).expect("create the folder");
    fs::write(
        moved.join("SCUS-94163.ini"),
        "[Main]\nUseSeparateConfigForDiscSet = true\n",
    )
    .expect("write the first disc");

    assert_eq!(
        open(&home, SECOND).expect("opened"),
        moved.join("SCUS-94164.ini")
    );
}

#[test]
fn disc_sets_that_cannot_be_read_leave_it_not_known_and_are_not_taken_for_none() {
    let home = Home::from_fixture("duckstation-native");
    fs::remove_file(home.path().join("usr/bin/resources/discsets.yaml")).expect("remove");

    let refused = open(&home, SECOND).expect_err("not known");

    assert!(
        matches!(&refused, AdapterError::DiscSetsUnreadable { game, .. } if game == SECOND),
        "{refused:?}"
    );
    assert!(refused.to_string().contains("discsets.yaml"), "{refused}");
}

#[test]
fn a_later_disc_is_judged_by_what_the_same_run_writes_in_the_first_discs_file() {
    let separate: &[(&str, &str, Value)] =
        &[("Main", "UseSeparateConfigForDiscSet", Value::Boolean(true))];
    let scale: &[(&str, &str, Value)] = &[("GPU", "ResolutionScale", Value::Integer(2))];
    // Whichever disc the run stages first.
    for order in [[FIRST, SECOND], [SECOND, FIRST]] {
        let home = Home::from_fixture("duckstation-native");
        let run_games: Vec<RunGame<'_>> = order
            .iter()
            .map(|game| {
                (
                    *game,
                    if *game == FIRST { separate } else { scale },
                    &[][..],
                )
            })
            .collect();

        let staged = run(&home, &run_games).unwrap_or_else(|err| panic!("{order:?}: {err}"));

        let second = staged
            .iter()
            .find(|(game, _)| game == SECOND)
            .expect("staged");
        assert_eq!(
            second.1.settings_file().expect("one settings file").path,
            games(&home).join("SCUS-94164.ini")
        );
    }
}

#[test]
fn a_run_that_turns_the_first_discs_separate_file_off_refuses_the_later_disc() {
    let home = Home::from_fixture("duckstation-native");
    write_first_disc(&home, "[Main]\nUseSeparateConfigForDiscSet = true\n");

    let Err(refused) = run(
        &home,
        &[
            (
                FIRST,
                &[("Main", "UseSeparateConfigForDiscSet", Value::Boolean(false))],
                &[],
            ),
            (
                SECOND,
                &[("GPU", "ResolutionScale", Value::Integer(2))],
                &[],
            ),
        ],
    ) else {
        panic!("not refused");
    };

    assert!(
        matches!(refused, AdapterError::LaterDisc { .. }),
        "{refused:?}"
    );
}

#[test]
fn where_a_later_disc_is_read_from_today_is_judged_by_the_files_on_disk() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    assert!(adapter.game_file(install, SECOND, FILE).is_err());

    write_first_disc(&home, "[Main]\nUseSeparateConfigForDiscSet = true\n");
    assert_eq!(
        adapter.game_file(install, SECOND, FILE).expect("its own"),
        games(&home).join("SCUS-94164.ini")
    );
}
