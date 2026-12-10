//! Loading an intent that names Dolphin, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, load};

fn load_dolphin(text: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("emulators/dolphin.toml");
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create emulators/");
    std::fs::write(path, text).expect("write the emulator file");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

fn game(id: &str) -> String {
    format!("[game.{id}.\"GameSettings.ini\".Video_Settings]\nInternalResolution = 4\n")
}

#[test]
fn a_game_named_by_its_six_character_game_id_loads() {
    let intent = load_dolphin(&game("GALE01")).expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn a_prefix_id_a_revision_id_and_a_malformed_id_are_refused_naming_the_entry() {
    let refused = |id: &str| load_dolphin(&game(id)).expect_err(id);
    assert_eq!(
        refused("GAL"),
        [
            "emulators/dolphin.toml:1: game `GAL` of `dolphin`: `GAL` is a 3-character prefix id: Dolphin's native id is the 6-character Game ID, such as GALE01"
        ]
    );
    assert!(refused("GALE01r2")[0].contains("`GALE01r2` is a revision id"));
    assert!(refused("galexx")[0].contains("`galexx` is not a Game ID"));
}
