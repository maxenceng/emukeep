//! Loading an intent that names Azahar, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, NativeKey, SemanticEntry, TargetCatalog, load};

fn files(emukeep: &str, azahar: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [("emukeep.toml", emukeep), ("emulators/azahar.toml", azahar)] {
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

fn load_azahar(text: &str) -> Result<Intent, Vec<String>> {
    files("", text)
}

fn game(id: &str) -> String {
    format!("[game.{id}.\"custom.ini\".Renderer]\nresolution_factor = 2\n")
}

#[test]
fn a_game_named_by_its_title_id_loads() {
    let intent = load_azahar(&game("0004000000033500")).expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn a_lower_case_a_wrong_length_an_update_and_a_dlc_id_are_each_refused_naming_the_entry() {
    let refused = |id: &str| load_azahar(&game(id)).expect_err(id);
    assert_eq!(
        refused("0004000E00033500"),
        [
            "emulators/azahar.toml:1: game `0004000E00033500` of `azahar`: `0004000E00033500` is an update id: Azahar's native id is the title id, sixteen upper-case hex digits, such as 0004000000033500"
        ]
    );
    assert!(refused("00040000001b5000")[0].contains("lower-case"));
    assert!(refused("000400000003350")[0].contains("sixteen digits"));
    assert!(refused("00040000000335000")[0].contains("sixteen digits"));
    assert!(refused("0004008C00033500")[0].contains("DLC id"));
    for id in ["00040000001b5000", "0004008C00033500"] {
        assert!(refused(id)[0].contains(&format!("game `{id}` of `azahar`")));
    }
}

#[test]
fn a_per_game_entry_in_a_section_only_the_global_file_reads_is_refused_naming_entry_and_section() {
    for section in [
        "Controls",
        "Camera",
        "Data%20Storage",
        "Miscellaneous",
        "Debugging",
        "WebService",
        "VideoDumping",
        "UI",
    ] {
        let toml = format!("[game.0004000000033500.\"custom.ini\".\"{section}\"]\nk = 1\n");
        let refused = load_azahar(&toml).expect_err(section);
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].contains(&format!("custom.ini › {section} › k")),
            "{refused:?}"
        );
        assert!(refused[0].contains(&format!("[{section}]")), "{refused:?}");
    }
}

#[test]
fn the_screenshot_path_is_the_one_ui_key_a_game_may_hold_and_the_rest_is_fine() {
    let toml = "[game.0004000000033500.\"custom.ini\".UI]\n\"Paths\\\\screenshotPath\" = \"/path/to/shots\"\n\
                [game.0004000000033500.\"custom.ini\".Layout]\nlayout_option = \"hybrid\"\n\
                [game.0004000000033500.\"custom.ini\".Utility]\ncustom_textures = true\n\
                [\"qt-config.ini\".\"Data%20Storage\"]\nuse_custom_storage = false\n";
    let loaded = load_azahar(toml);
    assert!(loaded.is_ok(), "{loaded:?}");
}

const PROFILE: &str = "[profile.default]\ntarget = \"display\"\n";

#[test]
fn a_native_entry_on_the_resolution_a_display_profile_owns_is_refused_at_load() {
    let refused = files(
        PROFILE,
        "[\"qt-config.ini\".Renderer]\nresolution_factor = 3\n",
    )
    .expect_err("refused");
    assert!(
        refused[0].contains("`qt-config.ini › Renderer › resolution_factor` of `azahar` is set globally and also written by display profile `default`"),
        "{refused:?}"
    );
    // The screenshot's own factor is another key, and a profile sets no aspect here.
    let fine = files(
        PROFILE,
        "[\"qt-config.ini\".UI]\nscreenshot_resolution_factor = 2\n[\"qt-config.ini\".Renderer]\naspect_ratio = 1\n",
    );
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn a_profile_scoped_native_entry_on_the_resolution_is_refused_and_a_per_game_one_wins() {
    let scoped = format!(
        "{PROFILE}[profile.default.azahar.\"qt-config.ini\".Renderer]\nresolution_factor = 6\n"
    );
    let refused = files(&scoped, "").expect_err("refused");
    assert!(
        refused[0].contains("written by display profile `default`"),
        "{refused:?}"
    );
    let per_game = game("0004000000033500");
    let loaded = files(PROFILE, &per_game);
    assert!(loaded.is_ok(), "{loaded:?}");
}

#[test]
fn a_native_entry_on_a_binding_a_3ds_layout_owns_is_refused_at_load() {
    let layout = "[layout.\"3ds\"]\na = \"south\"\n";
    let pad =
        "[\"qt-config.ini\".Controls]\n\"profiles\\\\1\\\\button_a\" = \"engine:sdl,button:1\"\n";
    let refused = files(layout, pad);
    assert!(refused.expect_err("refused")[0].contains("written by layout `3ds`"));
    // A layout of another system does not own them.
    assert!(files("[layout.gamecube]\na = \"south\"\n", pad).is_ok());
}

#[test]
fn the_catalog_reports_the_resolution_of_a_profile_and_the_bindings_of_a_3ds_layout() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{PROFILE}[layout.\"3ds\"]\na = \"south\"\n"),
        "[\"qt-config.ini\".Renderer]\nframe_limit = 50\n",
    )
    .expect("loads");

    let display = registry.semantic_keys("azahar", SemanticEntry::Profile(&intent.profiles()[0]));
    assert_eq!(
        display,
        [
            NativeKey::new("qt-config.ini", Some("Renderer"), "resolution_factor"),
            NativeKey::new("custom.ini", Some("Renderer"), "resolution_factor"),
        ]
    );

    let pads = registry.semantic_keys("azahar", SemanticEntry::Layout(&intent.layouts()[0]));
    for key in [
        "profiles\\1\\button_a",
        "profiles\\1\\circle_pad",
        "profiles\\3\\c_stick",
        "profiles\\8\\button_power",
    ] {
        assert!(
            pads.contains(&NativeKey::new("qt-config.ini", Some("Controls"), key)),
            "{key}"
        );
    }
    assert!(pads.iter().all(|key| key.file == "qt-config.ini"));
    // A system Azahar does not emulate owns nothing.
    let gamecube = files("[layout.gamecube]\na = \"south\"\n", "").expect("loads");
    assert!(
        registry
            .semantic_keys("azahar", SemanticEntry::Layout(&gamecube.layouts()[0]))
            .is_empty()
    );
}

#[test]
fn a_per_game_controls_entry_is_refused_as_azahar_has_no_per_game_input() {
    let toml =
        "[game.0004000000033500.\"custom.ini\".Controls]\n\"profiles\\\\1\\\\button_a\" = \"x\"\n";
    let refused = load_azahar(toml).expect_err("refused");
    assert!(refused[0].contains("[Controls]"), "{refused:?}");
}
