//! Staging per-game content into a game's files: the form that can yield files beside the game's
//! settings. An adapter whose content lives in the settings file (Dolphin's) behaves as it does
//! through `stage_content`, and has no file beside.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, DolphinAdapter, GameFiles, Host};
use emukeep_core::intent::Content;
use support::homes::Home;

const FILE: &str = "GameSettings.ini";
const CODES: &str = "[Gecko]\n$60 fps\n04000000 00000001\n";

fn adapter(home: &Home) -> DolphinAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    DolphinAdapter::new("dolphin", host)
}

#[test]
fn an_adapter_with_its_content_in_the_settings_file_yields_the_same_through_the_game_files() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = adapter(&home);
    let install = &adapter.installs()[0];
    let files = tempfile::tempdir().expect("temp dir");
    fs::create_dir(files.path().join("dolphin")).expect("create dolphin/");
    fs::write(files.path().join("dolphin/codes.ini"), CODES).expect("write the content");
    let place = Content::Place("dolphin/codes.ini".into());
    let enable = Content::Enable("60 fps".to_owned());

    let mut plain = adapter.open_game(install, "GM4E01", FILE).expect("opened");
    let mut game = GameFiles::new(adapter.open_game(install, "GM4E01", FILE).expect("opened"));
    for content in [&place, &enable] {
        adapter
            .stage_content(install, "GM4E01", &mut plain, files.path(), content)
            .expect("staged");
        adapter
            .stage_game_content(install, "GM4E01", &mut game, files.path(), content)
            .expect("staged");
    }

    assert_eq!(game.settings.codec.render(), plain.codec.render());
    assert!(
        game.beside.is_empty(),
        "Dolphin has no file of its own for content"
    );
    assert_eq!(game.changed().count(), 1, "only the settings file changed");
}
