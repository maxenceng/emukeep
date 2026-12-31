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

fn files(emukeep: &str, dolphin: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [
        ("emukeep.toml", emukeep),
        ("emulators/dolphin.toml", dolphin),
    ] {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        std::fs::write(path, text).expect("write an intent file");
    }
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

const PROFILE: &str = "[profile.default]\ntarget = \"display\"\naspect = \"display\"\n";

#[test]
fn a_native_entry_on_a_key_a_display_profile_owns_is_refused_at_load() {
    for key in ["InternalResolution", "AspectRatio"] {
        let refused =
            files(PROFILE, &format!("[\"GFX.ini\".Settings]\n{key} = 3\n")).expect_err(key);
        assert_eq!(
            refused,
            [format!(
                "emulators/dolphin.toml:2: `GFX.ini › Settings › {key}` of `dolphin` is set globally and also written by display profile `default`: keep one of the two (also at emukeep.toml:1)"
            )]
        );
    }
    let fine = files(
        PROFILE,
        "[\"GFX.ini\".Settings]\nShaderCompilationMode = 2\n",
    );
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn a_native_entry_on_a_binding_a_layout_owns_is_refused_at_load() {
    let gamecube = "[layout.gamecube]\na = \"south\"\n";
    let wii = "[layout.wii]\na = \"south\"\n";
    let pad = "[GCPadNew.ini.GCPad2]\n\"Buttons/A\" = \"`Button S`\"\n";
    let refused = files(gamecube, &pad.replace("GCPadNew.ini", "\"GCPadNew.ini\""));
    assert!(refused.expect_err("refused")[0].contains("written by layout `gamecube`"));
    let wiimote = "[\"WiimoteNew.ini\".Wiimote1]\n\"Classic/Buttons/A\" = \"`Button S`\"\n";
    assert!(files(wii, wiimote).expect_err("refused")[0].contains("written by layout `wii`"));
    // A layout of another system does not own them.
    assert!(files(gamecube, wiimote).is_ok());
}

#[test]
fn a_native_entry_on_where_a_layout_plugs_a_controller_in_is_refused_at_load() {
    let gamecube = "[layout.gamecube]\na = \"south\"\n";
    let wii = "[layout.wii]\na = \"south\"\n";
    let port = "[\"Dolphin.ini\".Core]\nSIDevice1 = 12\n";
    let source = "[\"WiimoteNew.ini\".Wiimote2]\nSource = 2\n";

    assert!(
        files(gamecube, port).expect_err("refused")[0].contains("written by layout `gamecube`")
    );
    assert!(files(wii, source).expect_err("refused")[0].contains("written by layout `wii`"));
    assert!(files(wii, port).is_ok());
    assert!(files(gamecube, source).is_ok());
}

#[test]
fn the_catalog_reports_the_keys_of_a_profile_and_a_layout_including_their_per_game_forms() {
    use emukeep_core::intent::{NativeKey, SemanticEntry, TargetCatalog};
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{PROFILE}[layout.gamecube]\na = \"south\"\n"),
        "[\"GFX.ini\".Settings]\nShowFPS = true\n",
    )
    .expect("loads");

    let display = registry.semantic_keys("dolphin", SemanticEntry::Profile(&intent.profiles()[0]));
    for (file, section) in [
        ("GFX.ini", "Settings"),
        ("GameSettings.ini", "Video_Settings"),
    ] {
        for key in ["InternalResolution", "AspectRatio"] {
            assert!(
                display.contains(&NativeKey::new(file, Some(section), key)),
                "{file} {key}"
            );
        }
    }

    let pads = registry.semantic_keys("dolphin", SemanticEntry::Layout(&intent.layouts()[0]));
    for key in [
        NativeKey::new("GCPadNew.ini", Some("GCPad1"), "Buttons/A"),
        NativeKey::new("GCPadNew.ini", Some("GCPad4"), "Device"),
        NativeKey::new("GameSettings.ini", Some("Controls"), "PadProfile1"),
    ] {
        assert!(pads.contains(&key), "{key}");
    }
    assert!(!pads.iter().any(|k| k.file == "WiimoteNew.ini"));
    assert!(
        registry
            .semantic_keys("rpcs3", SemanticEntry::Profile(&intent.profiles()[0]))
            .is_empty()
    );
}

fn with_emukeep(emukeep: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir_all(dir.path().join("emulators")).expect("create emulators/");
    std::fs::write(dir.path().join("emulators/dolphin.toml"), "").expect("dolphin.toml");
    // Eden renders the switch layout set beside Dolphin's.
    std::fs::write(dir.path().join("emulators/eden.toml"), "").expect("eden.toml");
    std::fs::write(dir.path().join("emukeep.toml"), emukeep).expect("emukeep.toml");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

#[test]
fn a_wii_layout_reading_motion_from_a_dsu_server_is_refused_as_dolphin_cannot_name_its_device() {
    let refused = with_emukeep("[layout.wii]\nmotion = \"dsu\"\n").expect_err("refused");

    assert!(
        refused[0].contains("dolphin cannot read motion from \"dsu\": expected \"pad\", \"off\""),
        "{refused:?}"
    );
    assert!(with_emukeep("[layout.wii]\nmotion = \"pad\"\n").is_ok());
    // The Switch's emulators both read one.
    assert!(with_emukeep("[layout.switch]\nmotion = \"dsu\"\n").is_ok());
}
