//! Loading an intent that names Eden, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, NativeKey, SemanticEntry, TargetCatalog, load};

fn files(emukeep: &str, eden: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [("emukeep.toml", emukeep), ("emulators/eden.toml", eden)] {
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

fn load_eden(text: &str) -> Result<Intent, Vec<String>> {
    files("", text)
}

fn game(id: &str) -> String {
    format!("[game.{id}.\"custom.ini\".Renderer]\nresolution_setup = 6\n")
}

#[test]
fn a_game_named_by_its_base_title_id_loads() {
    let intent = load_eden(&game("01007300020FA000")).expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn a_lower_case_a_wrong_length_an_update_and_a_dlc_id_are_each_refused_naming_the_entry() {
    let refused = |id: &str| load_eden(&game(id)).expect_err(id);
    assert_eq!(
        refused("01007300020FA800"),
        [
            "emulators/eden.toml:1: game `01007300020FA800` of `eden`: `01007300020FA800` is an update id: Eden's native id is the base title id, sixteen upper-case hex digits ending in 000, such as 01007300020FA000"
        ]
    );
    assert!(refused("01007300020fa000")[0].contains("lower-case"));
    assert!(refused("01007300020FA00")[0].contains("sixteen digits"));
    assert!(refused("01007300020FB001")[0].contains("DLC id"));
    for id in ["01007300020fa000", "01007300020FB001"] {
        assert!(refused(id)[0].contains(&format!("game `{id}` of `eden`")));
    }
}

#[test]
fn a_per_game_entry_in_a_section_only_the_global_file_reads_is_refused_naming_entry_and_section() {
    for section in [
        "Data%20Storage",
        "DisabledAddOns",
        "WebService",
        "Miscellaneous",
        "UI",
        "Paths",
        "Shortcuts",
    ] {
        let toml = format!("[game.01007300020FA000.\"custom.ini\".\"{section}\"]\nk = 1\n");
        let refused = load_eden(&toml).expect_err(section);
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].contains(&format!("custom.ini › {section} › k")),
            "{refused:?}"
        );
        assert!(refused[0].contains(&format!("[{section}]")), "{refused:?}");
    }
}

#[test]
fn the_same_section_is_fine_for_a_global_entry_and_a_game_can_hold_the_rest() {
    let toml = "[\"qt-config.ini\".\"Data%20Storage\"]\nload_directory = \"/path/to/load\"\n\
                [game.01007300020FA000.\"custom.ini\".Renderer]\nresolution_setup = 6\n\
                [game.01007300020FA000.\"custom.ini\".System]\nuse_docked_mode = 0\n";
    assert!(load_eden(toml).is_ok());
}

const PROFILE: &str =
    "[profile.default]\ntarget = \"display\"\naspect = \"display\"\ndocked = true\n";

#[test]
fn a_native_entry_on_a_key_a_display_profile_owns_is_refused_at_load() {
    for (section, key) in [
        ("Renderer", "resolution_setup"),
        ("Renderer", "aspect_ratio"),
        ("System", "use_docked_mode"),
    ] {
        let refused = files(
            PROFILE,
            &format!("[\"qt-config.ini\".{section}]\n{key} = 3\n"),
        )
        .expect_err(key);
        assert!(
            refused[0].contains(&format!("`qt-config.ini › {section} › {key}` of `eden` is set globally and also written by display profile `default`")),
            "{refused:?}"
        );
    }
    let fine = files(PROFILE, "[\"qt-config.ini\".Renderer]\ngpu_accuracy = 2\n");
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn a_profile_scoped_native_entry_on_an_owned_key_is_refused_too() {
    let scoped = format!(
        "{PROFILE}[profile.default.eden.\"qt-config.ini\".Renderer]\nresolution_setup = 6\n"
    );
    let refused = files(&scoped, "").expect_err("refused");
    assert!(
        refused[0].contains("written by display profile `default`"),
        "{refused:?}"
    );
}

#[test]
fn a_per_game_native_entry_wins_over_a_semantic_one() {
    let per_game = "[game.01007300020FA000.\"custom.ini\".Renderer]\nresolution_setup = 6\naspect_ratio = 1\n\
                    [game.01007300020FA000.\"custom.ini\".System]\nuse_docked_mode = 0\n";
    let loaded = files(PROFILE, per_game);
    assert!(loaded.is_ok(), "{loaded:?}");
}

#[test]
fn a_native_entry_on_a_binding_a_layout_owns_is_refused_at_load() {
    let switch = "[layout.switch]\na = \"south\"\n";
    let pad = "[\"qt-config.ini\".Controls]\nplayer_0_button_a = \"engine:sdl,button:1\"\n";
    let refused = files(switch, pad);
    assert!(refused.expect_err("refused")[0].contains("written by layout `switch`"));
    // A layout of another system does not own them.
    assert!(files("[layout.gamecube]\na = \"south\"\n", pad).is_ok());
}

#[test]
fn the_catalog_reports_the_keys_of_a_profile_and_a_layout_including_their_per_game_forms() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{PROFILE}[layout.switch]\na = \"south\"\n"),
        "[\"qt-config.ini\".Renderer]\ngpu_accuracy = 2\n",
    )
    .expect("loads");

    let display = registry.semantic_keys("eden", SemanticEntry::Profile(&intent.profiles()[0]));
    for file in ["qt-config.ini", "custom.ini"] {
        for (section, key) in [
            ("Renderer", "resolution_setup"),
            ("Renderer", "aspect_ratio"),
            ("System", "use_docked_mode"),
        ] {
            assert!(
                display.contains(&NativeKey::new(file, Some(section), key)),
                "{file} {key}"
            );
        }
    }
    assert_eq!(display.len(), 6);

    let pads = registry.semantic_keys("eden", SemanticEntry::Layout(&intent.layouts()[0]));
    for key in [
        NativeKey::new("qt-config.ini", Some("Controls"), "player_0_button_a"),
        NativeKey::new("qt-config.ini", Some("Controls"), "player_7_lstick"),
        NativeKey::new("qt-config.ini", Some("Controls"), "player_3_button_dup"),
        NativeKey::new("custom.ini", Some("Controls"), "player_0_profile_name"),
    ] {
        assert!(pads.contains(&key), "{key}");
    }
    assert!(
        !pads.contains(&NativeKey::new(
            "qt-config.ini",
            Some("Controls"),
            "player_8_button_a"
        )),
        "Eden has eight players, from 0"
    );
    // A system Eden does not emulate owns nothing.
    let gamecube = files("[layout.gamecube]\na = \"south\"\n", "").expect("loads");
    assert!(
        registry
            .semantic_keys("eden", SemanticEntry::Layout(&gamecube.layouts()[0]))
            .is_empty()
    );
}

#[test]
fn a_native_entry_on_the_disabled_add_ons_beside_an_enabling_is_refused_naming_both() {
    let native = "[\"qt-config.ini\".DisabledAddOns]\nsize = 0\n";
    let enabling = "[game.01007300020FA000]\nenable = [\"ModA\"]\n";

    let refused = load_eden(&format!("{native}{enabling}")).expect_err("refused");

    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].starts_with("emulators/eden.toml:2:"),
        "{refused:?}"
    );
    assert!(refused[0].contains("DisabledAddOns"), "{refused:?}");
    assert!(refused[0].contains("emulators/eden.toml:4"), "{refused:?}");
}

#[test]
fn a_native_entry_on_the_disabled_add_ons_loads_when_nothing_is_enabled() {
    let intent = load_eden("[\"qt-config.ini\".DisabledAddOns]\nsize = 0\n").expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn any_profile_owns_the_docked_flag_even_one_that_leaves_it_unset() {
    // Unset, the flag follows the device and the Switch layouts follow it: a native entry beside
    // it would let the file and the controller type disagree.
    let docked = "[\"qt-config.ini\".System]\nuse_docked_mode = 0\n";
    let refused = files(
        "[profile.tv]\nmatch = { min_height = 2000 }\n[profile.default]\n",
        docked,
    )
    .expect_err("refused");
    assert!(
        refused[0].contains(
            "use_docked_mode` of `eden` is set globally and also written by display profile"
        ),
        "{refused:?}"
    );
    assert!(
        files("", docked).is_ok(),
        "with no profile it is the user's own"
    );
}
