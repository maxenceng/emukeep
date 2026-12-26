//! Loading an intent that names DuckStation, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, NativeKey, SemanticEntry, TargetCatalog, load};

fn files(emukeep: &str, duckstation: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [
        ("emukeep.toml", emukeep),
        ("emulators/duckstation.toml", duckstation),
    ] {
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

fn game(id: &str) -> String {
    format!("[game.{id}.\"GameSettings.ini\".GPU]\nResolutionScale = 4\n")
}

fn load_game(id: &str) -> Result<Intent, Vec<String>> {
    files("", &game(id))
}

#[test]
fn a_game_named_by_its_serial_loads() {
    for id in ["SLUS-00594", "SCES-02153", "SLPM-86355"] {
        let intent = load_game(id).expect(id);
        assert_eq!(intent.entries().len(), 1, "{id}");
    }
}

#[test]
fn an_id_that_is_not_a_serial_is_refused_naming_the_entry() {
    let refused = |id: &str| load_game(id).expect_err(id);
    assert_eq!(
        refused("SLUS00594"),
        [
            "emulators/duckstation.toml:1: game `SLUS00594` of `duckstation`: `SLUS00594` is not a serial: DuckStation's native id is four upper-case letters, a dash and five digits, such as SLUS-00594"
        ]
    );
    for id in [
        "slus-00594",
        "SLUS-0059",
        "SLUS-005940",
        "SLU-00594",
        "SLUS-00594_1",
        "SLUS-0059A",
    ] {
        assert!(
            refused(id)[0].contains(&format!("`{id}` is not a serial")),
            "{id}"
        );
    }
}

#[test]
fn a_game_without_a_serial_is_refused_as_one_emukeep_does_not_handle() {
    for id in ["HASH-0123456789ABCDEF", "LSP-0123456789ABCDEF"] {
        let refused = load_game(id).expect_err(id);
        assert_eq!(refused.len(), 1, "{id}");
        assert!(
            refused[0].contains(&format!("`{id}` is a game DuckStation has no serial for")),
            "{id}: {refused:?}"
        );
    }
}

const PROFILE: &str = "[profile.default]\ntarget = \"display\"\naspect = \"display\"\n";

#[test]
fn a_native_entry_on_a_key_a_display_profile_owns_is_refused_at_load() {
    for (section, key) in [("GPU", "ResolutionScale"), ("Display", "AspectRatio")] {
        let refused = files(
            PROFILE,
            &format!("[\"settings.ini\".{section}]\n{key} = 3\n"),
        )
        .expect_err(key);
        assert_eq!(
            refused,
            [format!(
                "emulators/duckstation.toml:2: `settings.ini › {section} › {key}` of `duckstation` is set globally and also written by display profile `default`: keep one of the two (also at emukeep.toml:1)"
            )]
        );
    }
    let fine = files(PROFILE, "[\"settings.ini\".GPU]\nPGXPEnable = true\n");
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn a_profile_scoped_native_entry_on_an_owned_key_is_refused_too() {
    let scoped = format!(
        "{PROFILE}[profile.default.duckstation.\"settings.ini\".GPU]\nResolutionScale = 3\n"
    );
    let refused = files(&scoped, "").expect_err("refused");
    assert!(
        refused[0].contains("written by display profile `default`"),
        "{refused:?}"
    );
}

#[test]
fn a_per_game_native_entry_wins_over_a_semantic_one() {
    let per_game = "[game.SLUS-00594.\"GameSettings.ini\".GPU]\nResolutionScale = 3\n[game.SLUS-00594.\"GameSettings.ini\".Display]\nAspectRatio = \"16:9\"\n";
    let loaded = files(PROFILE, per_game);
    assert!(loaded.is_ok(), "{loaded:?}");
}

#[test]
fn a_native_entry_on_a_binding_a_layout_owns_is_refused_at_load() {
    let psx = "[layout.ps1]\ncross = \"south\"\n";
    let pad = "[\"settings.ini\".Pad2]\nCross = \"SDL-0/FaceSouth\"\n";
    let refused = files(psx, pad);
    assert!(refused.expect_err("refused")[0].contains("written by layout `ps1`"));
    // A layout of another system does not own them.
    assert!(files("[layout.gamecube]\na = \"south\"\n", pad).is_ok());
}

#[test]
fn the_catalog_reports_the_keys_of_a_profile_and_a_layout_including_their_per_game_forms() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{PROFILE}[layout.ps1]\ncross = \"south\"\n"),
        "[\"settings.ini\".GPU]\nPGXPEnable = true\n",
    )
    .expect("loads");

    let display =
        registry.semantic_keys("duckstation", SemanticEntry::Profile(&intent.profiles()[0]));
    for file in ["settings.ini", "GameSettings.ini"] {
        for (section, key) in [("GPU", "ResolutionScale"), ("Display", "AspectRatio")] {
            assert!(
                display.contains(&NativeKey::new(file, Some(section), key)),
                "{file} {key}"
            );
        }
    }
    assert_eq!(display.len(), 4);

    let pads = registry.semantic_keys("duckstation", SemanticEntry::Layout(&intent.layouts()[0]));
    for key in [
        NativeKey::new("settings.ini", Some("Pad1"), "Cross"),
        NativeKey::new("settings.ini", Some("Pad8"), "LargeMotor"),
        NativeKey::new("settings.ini", Some("Pad3"), "LUp"),
        NativeKey::new(
            "GameSettings.ini",
            Some("ControllerPorts"),
            "InputProfileName",
        ),
        NativeKey::new(
            "GameSettings.ini",
            Some("ControllerPorts"),
            "UseGameSettingsForController",
        ),
    ] {
        assert!(pads.contains(&key), "{key}");
    }
    assert!(
        !pads.contains(&NativeKey::new("settings.ini", Some("Pad9"), "Cross")),
        "DuckStation has eight pad sections"
    );
    // A system DuckStation does not emulate owns nothing.
    let gamecube = files("[layout.gamecube]\na = \"south\"\n", "").expect("loads");
    assert!(
        registry
            .semantic_keys("duckstation", SemanticEntry::Layout(&gamecube.layouts()[0]))
            .is_empty()
    );
}
