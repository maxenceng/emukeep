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

fn files(emukeep: &str, pcsx2: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [("emukeep.toml", emukeep), ("emulators/pcsx2.toml", pcsx2)] {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        std::fs::write(path, text).expect("write an intent file");
    }
    // Dolphin renders the gamecube layout the tests set beside this emulator's own.
    std::fs::write(dir.path().join("emulators/dolphin.toml"), "").expect("write dolphin.toml");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

const PROFILE: &str = "[profile.default]\ntarget = \"display\"\naspect = \"display\"\n";

#[test]
fn a_native_entry_on_a_key_a_display_profile_owns_is_refused_at_load() {
    for key in ["upscale_multiplier", "AspectRatio"] {
        let refused = files(
            PROFILE,
            &format!("[\"PCSX2.ini\".\"EmuCore/GS\"]\n{key} = 3\n"),
        )
        .expect_err(key);
        assert_eq!(
            refused,
            [format!(
                "emulators/pcsx2.toml:2: `PCSX2.ini › EmuCore/GS › {key}` of `pcsx2` is set globally and also written by display profile `default`: keep one of the two (also at emukeep.toml:1)"
            )]
        );
    }
    let fine = files(
        PROFILE,
        "[\"PCSX2.ini\".\"EmuCore/GS\"]\nhw_mipmap = true\n",
    );
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn a_profile_scoped_native_entry_on_an_owned_key_is_refused_too() {
    let scoped = format!(
        "{PROFILE}[profile.default.pcsx2.\"PCSX2.ini\".\"EmuCore/GS\"]\nupscale_multiplier = 3\n"
    );
    let refused = files(&scoped, "").expect_err("refused");
    assert!(
        refused[0].contains("written by display profile `default`"),
        "{refused:?}"
    );
}

#[test]
fn a_per_game_native_entry_wins_over_a_semantic_one() {
    let per_game = "[game.SLUS-21269_28703748.\"GameSettings.ini\".\"EmuCore/GS\"]\nupscale_multiplier = 3\nAspectRatio = \"16:9\"\n";
    let loaded = files(PROFILE, per_game);
    assert!(loaded.is_ok(), "{loaded:?}");
}

#[test]
fn a_native_entry_on_a_binding_a_layout_owns_is_refused_at_load() {
    let ps2 = "[layout.ps2]\ncross = \"south\"\n";
    let pad = "[\"PCSX2.ini\".Pad2]\nCross = \"SDL-0/FaceSouth\"\n";
    let refused = files(ps2, pad);
    assert!(refused.expect_err("refused")[0].contains("written by layout `ps2`"));
    // A layout of another system does not own them.
    assert!(files("[layout.gamecube]\na = \"south\"\n", pad).is_ok());
}

#[test]
fn the_catalog_reports_the_keys_of_a_profile_and_a_layout_including_their_per_game_forms() {
    use emukeep_core::intent::{NativeKey, SemanticEntry, TargetCatalog};
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{PROFILE}[layout.ps2]\ncross = \"south\"\n"),
        "[\"PCSX2.ini\".\"EmuCore/GS\"]\nhw_mipmap = true\n",
    )
    .expect("loads");

    let display = registry.semantic_keys("pcsx2", SemanticEntry::Profile(&intent.profiles()[0]));
    for file in ["PCSX2.ini", "GameSettings.ini"] {
        for key in ["upscale_multiplier", "AspectRatio"] {
            assert!(
                display.contains(&NativeKey::new(file, Some("EmuCore/GS"), key)),
                "{file} {key}"
            );
        }
    }
    assert_eq!(display.len(), 4);

    let pads = registry.semantic_keys("pcsx2", SemanticEntry::Layout(&intent.layouts()[0]));
    for key in [
        NativeKey::new("PCSX2.ini", Some("Pad1"), "Cross"),
        NativeKey::new("PCSX2.ini", Some("Pad8"), "LargeMotor"),
        NativeKey::new("PCSX2.ini", Some("Pad3"), "LUp"),
        NativeKey::new("GameSettings.ini", Some("EmuCore"), "InputProfileName"),
    ] {
        assert!(pads.contains(&key), "{key}");
    }
    assert!(
        !pads.contains(&NativeKey::new("PCSX2.ini", Some("Pad9"), "Cross")),
        "PCSX2 has eight pad sections"
    );
    // A system PCSX2 does not emulate owns nothing.
    let gamecube = files("[layout.gamecube]\na = \"south\"\n", "").expect("loads");
    assert!(
        registry
            .semantic_keys("pcsx2", SemanticEntry::Layout(&gamecube.layouts()[0]))
            .is_empty()
    );
}
