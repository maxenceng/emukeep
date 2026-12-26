//! Loading an intent that names Ryubing, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, NativeKey, SemanticEntry, TargetCatalog, load};

fn files(emukeep: &str, ryubing: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [
        ("emukeep.toml", emukeep),
        ("emulators/ryubing.toml", ryubing),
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
    format!("[game.\"{id}\".\"Config.json\"]\nres_scale = 2\n")
}

fn key(name: &str) -> NativeKey {
    NativeKey::new("Config.json", None, name)
}

const PROFILE: &str =
    "[profile.default]\ntarget = \"display\"\naspect = \"display\"\ndocked = true\n";

#[test]
fn a_game_named_by_its_base_title_id_loads() {
    let intent = files("", &game("01007300020fa000")).expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn an_upper_case_a_wrong_length_an_update_and_a_dlc_id_are_each_refused_naming_the_entry() {
    let refused = |id: &str| files("", &game(id)).expect_err(id);
    assert_eq!(
        refused("01007300020FA000"),
        [
            "emulators/ryubing.toml:1: game `01007300020FA000` of `ryubing`: `01007300020FA000` has upper-case digits: Ryubing's native id is the base title id, sixteen lower-case hex digits ending in 000, such as 01007300020fa000"
        ]
    );
    assert!(refused("01007300020fa00")[0].contains("sixteen digits"));
    assert!(refused("01007300020fa0000")[0].contains("sixteen digits"));
    assert!(refused("01007300020fa800")[0].contains("update id"));
    assert!(refused("01007300020fb001")[0].contains("DLC id"));
    for id in ["01007300020fa800", "01007300020fb001"] {
        assert!(refused(id)[0].contains(&format!("game `{id}` of `ryubing`")));
    }
}

#[test]
fn a_per_game_entry_on_a_key_only_the_global_file_is_read_for_is_refused_naming_the_entry() {
    for name in [
        "start_fullscreen",
        "hotkeys",
        "game_dirs",
        "update_checker_type",
        "language_code",
    ] {
        let toml = format!("[game.\"01007300020fa000\".\"Config.json\"]\n{name} = 1\n");
        let refused = files("", &toml).expect_err(name);
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].contains(&format!("Config.json › {name}")),
            "{refused:?}"
        );
        assert!(refused[0].contains("global Config.json"), "{refused:?}");
    }
    let nested =
        "[game.\"01007300020fa000\".\"Config.json\".window_startup]\nwindow_maximized = true\n";
    assert!(files("", nested).is_err());
}

#[test]
fn the_same_key_is_fine_globally_and_the_keys_a_game_reads_are_fine_per_game() {
    let toml = "[\"Config.json\"]\nstart_fullscreen = true\n\
                [game.\"01007300020fa000\".\"Config.json\"]\nres_scale = 2\ndocked_mode = false\n\
                hide_cursor = 2\nuse_input_global_config = true\n";
    assert!(files("", toml).is_ok());
}

#[test]
fn a_global_or_profile_scoped_native_entry_on_what_a_profile_owns_is_refused_and_a_per_game_one_wins()
 {
    for name in [
        "res_scale",
        "res_scale_custom",
        "aspect_ratio",
        "docked_mode",
    ] {
        let toml = format!("[\"Config.json\"]\n{name} = 1\n");
        let refused = files(PROFILE, &toml).expect_err(name);
        assert!(
            refused[0].contains(&format!(
                "`Config.json › {name}` of `ryubing` is set globally and also written by display profile `default`"
            )),
            "{refused:?}"
        );
    }
    let scoped = format!(
        "{PROFILE}[profile.default.ryubing.\"Config.json\"]\naspect_ratio = \"Fixed4x3\"\n"
    );
    assert!(files(&scoped, "").expect_err("refused")[0].contains("written by display profile"));

    let per_game =
        "[game.\"01007300020fa000\".\"Config.json\"]\nres_scale = 2\naspect_ratio = \"Fixed4x3\"\n";
    assert!(files(PROFILE, per_game).is_ok());
    assert!(files(PROFILE, "[\"Config.json\"]\nscaling_filter = \"Fsr\"\n").is_ok());
}

#[test]
fn a_global_entry_on_the_pads_a_switch_layout_owns_is_refused_and_another_systems_layout_owns_nothing()
 {
    let switch = "[layout.switch]\na = \"south\"\n";
    for name in [
        "input_config",
        "player_input_assignments",
        "use_input_global_config",
    ] {
        let toml = format!("[\"Config.json\"]\n{name} = true\n");
        let refused = files(switch, &toml).expect_err(name);
        assert!(
            refused[0].contains("written by layout `switch`"),
            "{refused:?}"
        );
    }
    let nested = "[\"Config.json\".\"input_config/0\"]\nbackend = \"GamepadSDL3\"\n";
    assert!(files(switch, nested).expect_err("refused")[0].contains("written by layout `switch`"));
    assert!(files("", nested).is_ok());
    assert!(
        files(
            "[layout.gamecube]\na = \"south\"\n",
            "[\"Config.json\"]\ninput_config = true\n"
        )
        .is_ok()
    );
}

#[test]
fn the_catalog_reports_the_keys_of_a_profile_and_a_layout() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{PROFILE}[layout.switch]\na = \"south\"\n"),
        "[\"Config.json\"]\nscaling_filter = \"Fsr\"\n",
    )
    .expect("loads");

    let display = registry.semantic_keys("ryubing", SemanticEntry::Profile(&intent.profiles()[0]));
    assert_eq!(
        display,
        [
            key("res_scale"),
            key("res_scale_custom"),
            key("aspect_ratio"),
            key("docked_mode")
        ]
    );
    let pads = registry.semantic_keys("ryubing", SemanticEntry::Layout(&intent.layouts()[0]));
    let item = |section, name| NativeKey::new("Config.json", Some(section), name);
    for owned in [
        key("input_config"),
        key("player_input_assignments"),
        key("use_input_global_config"),
        item("input_config/0", "backend"),
        item("input_config/8/left_joycon", "button_l"),
        item("player_input_assignments/1/devices/0", "type"),
    ] {
        assert!(pads.contains(&owned), "{owned}");
    }
    assert!(pads.iter().all(|key| !key.to_string().contains('*')));
    let gamecube = files("[layout.gamecube]\na = \"south\"\n", "").expect("loads");
    assert!(
        registry
            .semantic_keys("ryubing", SemanticEntry::Layout(&gamecube.layouts()[0]))
            .is_empty()
    );
}

#[test]
fn any_profile_owns_the_docked_flag_even_one_that_leaves_it_unset() {
    let docked = "[\"Config.json\"]\ndocked_mode = false\n";
    let refused = files("[profile.default]\n", docked).expect_err("refused");
    assert!(
        refused[0].contains("docked_mode` of `ryubing` is set globally and also written by display profile `default`"),
        "{refused:?}"
    );
    assert!(
        files("", docked).is_ok(),
        "with no profile it is the user's own"
    );
}
