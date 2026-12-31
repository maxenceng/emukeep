//! Gecko and Action Replay codes: placed from `files/` into a game's user GameSettings and
//! enabled by name.

mod support;

use std::fs;
use std::path::Path;

use emukeep_core::adapters::{
    Adapter, AdapterError, DolphinAdapter, GameFiles, Host, OpenFile, Run,
};
use emukeep_core::intent::Content;
use support::homes::Home;

const FILE: &str = "GameSettings.ini";
const CONTENT: &str =
    "[Gecko]\n$60 fps\n04000000 00000001\n[ActionReplay]\n$Infinite health\n0A000000 00000001\n";

fn adapter(home: &Home) -> DolphinAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    DolphinAdapter::new("dolphin", host)
}

/// A `files/` dir holding `dolphin/codes.ini`.
fn files() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir(dir.path().join("dolphin")).expect("create dolphin/");
    fs::write(dir.path().join("dolphin/codes.ini"), CONTENT).expect("write the content file");
    dir
}

fn stage(
    adapter: &DolphinAdapter,
    game: &str,
    files: &Path,
    content: &Content,
) -> Result<OpenFile, AdapterError> {
    let install = &adapter.installs()[0];
    let mut game_files = GameFiles::new(adapter.open_game(install, game, FILE)?);
    adapter.stage_content(
        install,
        game,
        &mut game_files,
        files,
        content,
        &Run::empty(),
    )?;
    assert!(game_files.beside.is_empty(), "codes live in the settings");
    Ok(game_files.settings.remove(0))
}

fn place() -> Content {
    Content::Place("dolphin/codes.ini".into())
}

#[test]
fn placing_a_code_adds_it_to_the_games_gecko_and_action_replay_sections() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = adapter(&home);
    let files = files();

    let open = stage(&adapter, "GM4E01", files.path(), &place()).expect("staged");
    open.save().expect("saved");

    let written = fs::read_to_string(&open.path).expect("created");
    assert_eq!(written, CONTENT);
}

fn enable(name: &str) -> Content {
    Content::Enable(name.into())
}

#[test]
fn placing_a_code_that_is_already_there_by_name_changes_nothing() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = adapter(&home);
    let files = files();
    stage(&adapter, "GM4E01", files.path(), &place())
        .expect("staged")
        .save()
        .expect("saved");

    let again = stage(&adapter, "GM4E01", files.path(), &place()).expect("staged");

    assert!(!again.changed());
}

#[test]
fn a_code_in_the_users_own_game_settings_is_enabled_once() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = adapter(&home);
    let install = &adapter.installs()[0];
    let path = adapter.game_file(install, "GM4E01", FILE).expect("a path");
    fs::create_dir_all(path.parent().expect("a parent")).expect("create GameSettings");
    fs::write(&path, "[Gecko]\n$My code\n04000000 00000001\n").expect("write");
    let nowhere = Path::new("/nonexistent");

    let mut open = GameFiles::new(adapter.open_game(install, "GM4E01", FILE).expect("opened"));
    let on = |open: &mut GameFiles| {
        adapter
            .stage_content(
                install,
                "GM4E01",
                open,
                nowhere,
                &enable("My code"),
                &Run::empty(),
            )
            .expect("staged");
    };
    on(&mut open);
    let once = open
        .settings_file()
        .expect("one settings file")
        .codec
        .render()
        .to_owned();
    assert_eq!(
        once,
        "[Gecko]\n$My code\n04000000 00000001\n[Gecko_Enabled]\n$My code\n"
    );
    on(&mut open);
    assert_eq!(
        open.settings_file()
            .expect("one settings file")
            .codec
            .render(),
        once,
        "enabling twice changes nothing"
    );
}

#[test]
fn a_code_placed_in_the_same_run_can_be_enabled() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = adapter(&home);
    let install = &adapter.installs()[0];
    let files = files();
    let mut open = GameFiles::new(adapter.open_game(install, "GM4E01", FILE).expect("opened"));

    for content in [place(), enable("Infinite health")] {
        adapter
            .stage_content(
                install,
                "GM4E01",
                &mut open,
                files.path(),
                &content,
                &Run::empty(),
            )
            .expect("staged");
    }

    assert!(
        open.settings_file()
            .expect("one settings file")
            .codec
            .render()
            .ends_with("[ActionReplay_Enabled]\n$Infinite health\n")
    );
}

#[test]
fn a_code_dolphin_ships_is_enabled_without_the_shipped_file_being_touched() {
    for fixture in ["dolphin-native", "dolphin-flatpak"] {
        let home = Home::from_fixture(fixture);
        let adapter = if fixture == "dolphin-native" {
            adapter(&home)
        } else {
            DolphinAdapter::new("dolphin", Host::at(home.path()))
        };
        let before = support::doctor::snapshot(home.path());

        // The shipped GAL.ini, for the 3-character prefix, has `Trophy Viewer`.
        let open = stage(
            &adapter,
            "GALP01",
            Path::new("/nonexistent"),
            &enable("Trophy Viewer"),
        )
        .expect("staged");

        assert!(
            open.codec
                .render()
                .ends_with("[Gecko_Enabled]\n$Trophy Viewer\n"),
            "{fixture}"
        );
        assert_eq!(support::doctor::snapshot(home.path()), before, "{fixture}");
    }
}

#[test]
fn a_code_found_nowhere_is_refused_naming_the_code_and_the_game() {
    let home = Home::from_fixture("dolphin-native");
    let err = stage(
        &adapter(&home),
        "GALE01",
        Path::new("/nonexistent"),
        &enable("No such code"),
    )
    .err()
    .expect("refused");

    assert!(matches!(err, AdapterError::ContentNotFound { .. }));
    let text = err.to_string();
    assert!(
        text.contains("`No such code`") && text.contains("`GALE01`"),
        "{text}"
    );
}

#[test]
fn a_code_only_a_revision_file_ships_is_refused() {
    let home = Home::from_fixture("dolphin-native");
    let sys = home.path().join("usr/share/dolphin-emu/sys/GameSettings");
    fs::write(
        sys.join("GALE01r2.ini"),
        "[Gecko]\n$Revision only\n04000000 00000001\n",
    )
    .expect("write a revision file");

    let err = stage(
        &adapter(&home),
        "GALE01",
        Path::new("/nonexistent"),
        &enable("Revision only"),
    )
    .err()
    .expect("refused");

    assert!(matches!(err, AdapterError::ContentNotFound { .. }), "{err}");
}
