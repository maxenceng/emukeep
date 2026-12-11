//! Loading an intent that names PCSX2, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, load};

fn load_pcsx2(text: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("emulators/pcsx2.toml");
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create emulators/");
    std::fs::write(path, text).expect("write the emulator file");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

fn game(id: &str) -> String {
    format!("[game.{id}.\"GameSettings.ini\".\"EmuCore/GS\"]\nupscale_multiplier = 4\n")
}

#[test]
fn a_game_named_by_its_serial_and_crc_loads() {
    let intent = load_pcsx2(&game("SLUS-21269_28703748")).expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn a_serial_alone_a_crc_alone_and_a_malformed_id_are_refused_naming_the_entry() {
    let refused = |id: &str| load_pcsx2(&game(id)).expect_err(id);
    assert_eq!(
        refused("SLUS-21269"),
        [
            "emulators/pcsx2.toml:1: game `SLUS-21269` of `pcsx2`: `SLUS-21269` is a serial without its CRC: PCSX2's native id is <SERIAL>_<CRC>, such as SLUS-21269_28703748"
        ]
    );
    assert!(refused("28703748")[0].contains("`28703748` is a CRC without its serial"));
    assert!(refused("SLUS-21269_6f8545db")[0].contains("8 upper-case hex digits"));
    assert!(refused("SLUS-21269_28703748_1")[0].contains("`SLUS-21269_28703748_1`"));
}
