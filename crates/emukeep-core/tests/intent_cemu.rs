//! Loading an intent that names Cemu, with the adapter registry as the catalog.

use std::collections::BTreeMap;
use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{
    Content, Enabling, Intent, NativeKey, SemanticEntry, TargetCatalog, load,
};

fn files(emukeep: &str, cemu: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [("emukeep.toml", emukeep), ("emulators/cemu.toml", cemu)] {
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

fn load_cemu(text: &str) -> Result<Intent, Vec<String>> {
    files("", text)
}

fn game(id: &str) -> String {
    format!("[game.{id}.\"gameProfile.ini\".Graphics]\ngraphics_api = 1\n")
}

#[test]
fn a_game_named_by_sixteen_lower_case_hex_digits_loads() {
    for id in ["00050000101c9500", "00050002101c9500", "0005001010004000"] {
        let intent = load_cemu(&game(id)).unwrap_or_else(|err| panic!("{id}: {err:?}"));
        assert_eq!(intent.entries().len(), 1, "{id}");
    }
}

#[test]
fn an_upper_case_a_wrong_length_an_update_and_a_dlc_id_are_each_refused_naming_the_entry() {
    let refused = |id: &str| load_cemu(&game(id)).expect_err(id);
    assert!(refused("00050000101C9500")[0].contains("upper-case"));
    assert!(refused("00050000101c950")[0].contains("sixteen digits"));
    assert!(refused("00050000101c95000")[0].contains("sixteen digits"));
    assert!(refused("0005000e101c9500")[0].contains("update id"));
    assert!(refused("0005000c101c9500")[0].contains("DLC id"));
    assert!(refused("00050000101c950g")[0].contains("not a title id"));
    assert_eq!(
        refused("0005000e101c9500"),
        [
            "emulators/cemu.toml:1: game `0005000e101c9500` of `cemu`: `0005000e101c9500` is an update id: Cemu names a game's profile after its base title id, sixteen lower-case hex digits, such as 00050000101c9500"
        ]
    );
}

fn enabling(intent: &Intent) -> Vec<&Enabling> {
    intent
        .content()
        .iter()
        .filter_map(|c| match &c.content {
            Content::Enable(enabling) => Some(enabling),
            Content::Place(_) => None,
        })
        .collect()
}

#[test]
fn enable_takes_a_pack_name_or_a_table_with_the_presets_by_category() {
    let toml = "enable = [\n  \"BreathOfTheWild_60FPS\",\n  { name = \"BreathOfTheWild/Graphics\", presets = { Resolution = \"1920x1080 (Full HD)\", \"\" = \"Default\" } },\n  { name = \"Plain\" },\n]\n";

    let intent = load_cemu(toml).expect("loads");

    let presets = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    assert_eq!(
        enabling(&intent),
        [
            &Enabling::from("BreathOfTheWild_60FPS"),
            &Enabling {
                name: "BreathOfTheWild/Graphics".into(),
                presets: presets(&[("Resolution", "1920x1080 (Full HD)"), ("", "Default")]),
            },
            &Enabling::from("Plain"),
        ]
    );
}

#[test]
fn an_enable_table_that_is_not_a_name_with_presets_is_refused_naming_the_entry() {
    let refused = |toml: &str| load_cemu(toml).expect_err(toml);
    assert!(refused("enable = [{ presets = { A = \"b\" } }]")[0].contains("needs a `name`"));
    assert!(
        refused("enable = [{ name = \"P\", preset = {} }]")[0].contains("unknown key `preset`")
    );
    assert!(
        refused("enable = [{ name = \"P\", presets = { A = 1 } }]")[0].contains("must be a string")
    );
    assert!(refused("enable = [{ name = \"\" }]")[0].contains("must not be empty"));
    assert!(
        refused("enable = [{ name = \"P\", presets = { A = \"\" } }]")[0]
            .contains("must not be empty")
    );
    assert!(refused("enable = [{ name = \"P\" }, 3]")[0].contains("must be a string"));
}

#[test]
fn presets_on_a_target_that_has_none_are_refused_naming_the_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("emulators/eden.toml");
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
    std::fs::write(
        &path,
        "[game.01007300020FA000]\nenable = [{ name = \"ModA\", presets = { A = \"b\" } }]\n",
    )
    .expect("write");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));

    let refused = load(dir.path(), &registry).expect_err("refused");

    assert_eq!(refused.len(), 1, "{refused:?}");
    let message = refused[0].to_string();
    assert!(message.starts_with("emulators/eden.toml:2:"), "{message}");
    assert!(message.contains("`ModA`"), "{message}");
    assert!(message.contains("presets"), "{message}");
}

#[test]
fn a_pack_is_global_so_place_and_enable_under_a_game_are_refused_naming_the_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir_all(dir.path().join("files/Pack")).expect("create files");
    std::fs::write(dir.path().join("files/Pack/rules.txt"), "[Definition]\n").expect("write");
    for (what, toml, line) in [
        (
            "enable",
            "[game.00050000101c9500]\nenable = [\"BotW\"]\n",
            "emulators/cemu.toml:2:",
        ),
        (
            "place",
            "[game.00050000101c9500]\nplace = [\"Pack\"]\n",
            "emulators/cemu.toml:2:",
        ),
    ] {
        let path = dir.path().join("emulators/cemu.toml");
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        std::fs::write(&path, toml).expect("write");
        let registry = AdapterRegistry::new(Path::new("/path/to/home"));

        let refused = load(dir.path(), &registry).expect_err(what);

        assert_eq!(refused.len(), 1, "{what}: {refused:?}");
        let message = refused[0].to_string();
        assert!(message.starts_with(line), "{what}: {message}");
        assert!(message.contains("graphic pack"), "{what}: {message}");
        assert!(message.contains("00050000101c9500"), "{what}: {message}");
    }
    // Globally the same entries load.
    std::fs::write(
        dir.path().join("emulators/cemu.toml"),
        "enable = [\"BotW\"]\nplace = [\"Pack\"]\n",
    )
    .expect("write");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    assert!(load(dir.path(), &registry).is_ok());
}

#[test]
fn a_native_entry_on_the_pack_list_beside_an_enabling_is_refused_naming_both() {
    let native = "[\"settings.xml\".\"content/GraphicPack/Entry/0\"]\n\"@filename\" = \"graphicPacks/A/rules.txt\"\n";
    let enabling = "enable = [\"A\"]\n";

    let refused = load_cemu(&format!("{enabling}{native}")).expect_err("refused");

    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].starts_with("emulators/cemu.toml:3:"),
        "{refused:?}"
    );
    assert!(refused[0].contains("GraphicPack"), "{refused:?}");
    assert!(refused[0].contains("emulators/cemu.toml:1"), "{refused:?}");
}

#[test]
fn a_numbered_spelling_of_the_pack_list_is_the_pack_list_too() {
    let native = "[\"settings.xml\".\"content/0/GraphicPack/0/Entry/0\"]\n\"@disabled\" = true\n";
    assert!(load_cemu(native).is_ok());
    assert!(load_cemu(&format!("enable = [\"A\"]\n{native}")).is_err());
}

#[test]
fn a_native_entry_on_the_pack_list_loads_when_nothing_is_enabled_and_so_do_other_keys() {
    let native = "[\"settings.xml\".\"content/GraphicPack/Entry/0\"]\n\"@filename\" = \"graphicPacks/A/rules.txt\"\n";
    assert!(load_cemu(native).is_ok());
    let other = "[\"settings.xml\".content]\ncheck_update = false\n[\"settings.xml\".\"content/Graphic\"]\napi = 1\n";
    assert!(load_cemu(&format!("enable = [\"A\"]\n{other}")).is_ok());
}

const LAYOUT: &str = "[layout.wiiu]\na = \"south\"\n";

#[test]
fn a_native_entry_on_a_binding_a_layout_owns_is_refused_at_load_and_a_per_game_one_wins() {
    let binding = "[\"controllerProfiles/controller0.xml\".\"emulated_controller/controller/mappings/entry/3\"]\nbutton = 7\n";
    let refused = files(LAYOUT, binding).expect_err("refused");
    assert!(
        refused[0].contains("written by layout `wiiu`"),
        "{refused:?}"
    );
    // Neither may an entry of one display profile set it.
    let scoped = files(
        &format!(
            "{LAYOUT}[profile.default]\n[profile.default.cemu.{}",
            &binding[1..]
        ),
        "",
    )
    .expect_err("refused");
    assert!(scoped[0].contains("written by layout `wiiu`"), "{scoped:?}");
    // Another system's layout does not own it.
    assert!(files("[layout.gamecube]\na = \"south\"\n", binding).is_ok());
    // A per-game entry on the profile selector wins over the layout.
    let per_game =
        "[game.00050000101c9500.\"gameProfile.ini\".Controller]\ncontroller1 = \"Deck-P1\"\n";
    let loaded = files(LAYOUT, per_game);
    assert!(loaded.is_ok(), "{loaded:?}");
}

#[test]
fn a_native_entry_on_a_setting_around_the_bindings_is_refused_as_the_layout_writes_the_whole_file()
{
    for setting in [
        "[\"controllerProfiles/controller1.xml\".\"emulated_controller/controller\"]\nrumble = 1\n",
        "[\"controllerProfiles/controller0.xml\".emulated_controller]\ntype = \"Wii U Pro Controller\"\n",
        "[\"controllerProfiles/controller0.xml\".\"emulated_controller/controller/axis\"]\ndeadzone = 0.1\n",
    ] {
        let refused = files(LAYOUT, setting).expect_err("refused");
        assert!(
            refused[0].contains("written by layout `wiiu`"),
            "{refused:?}"
        );
    }
}

#[test]
fn the_catalog_reports_the_bindings_of_the_eight_controller_files_and_the_games_profile_names() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(
        &format!("{LAYOUT}[profile.default]\ntarget = \"display\"\naspect = \"display\"\n"),
        "",
    )
    .expect("loads");

    let layout = registry.semantic_keys("cemu", SemanticEntry::Layout(&intent.layouts()[0]));

    for key in [
        NativeKey::new(
            "controllerProfiles/controller0.xml",
            Some("emulated_controller/controller/mappings/entry/0"),
            "button",
        ),
        NativeKey::new(
            "controllerProfiles/controller7.xml",
            Some("emulated_controller/controller/mappings/entry/26"),
            "button",
        ),
        NativeKey::new("gameProfile.ini", Some("Controller"), "controller1"),
        NativeKey::new("gameProfile.ini", Some("Controller"), "controller8"),
    ] {
        assert!(layout.contains(&key), "{key}");
    }
    assert!(
        !layout.contains(&NativeKey::new(
            "controllerProfiles/controller8.xml",
            Some("emulated_controller/controller/mappings/entry/0"),
            "button",
        )),
        "Cemu has eight controller files, from 0"
    );
    assert!(
        !layout.contains(&NativeKey::new(
            "gameProfile.ini",
            Some("Controller"),
            "controller9"
        )),
        "a game profile has eight"
    );
    // A system Cemu does not emulate owns nothing.
    let gamecube = files("[layout.gamecube]\na = \"south\"\n", "").expect("loads");
    assert!(
        registry
            .semantic_keys("cemu", SemanticEntry::Layout(&gamecube.layouts()[0]))
            .is_empty()
    );
    // A display profile owns no key: its presets are chosen at launch, and a preset the user
    // names in `enable` is theirs and wins.
    assert!(
        registry
            .semantic_keys("cemu", SemanticEntry::Profile(&intent.profiles()[0]))
            .is_empty()
    );
}

const PRESET: &str = "enable = [{ name = \"BreathOfTheWild/Graphics\", presets = { Resolution = \"1920x1080\" } }]\n";

#[test]
fn an_enable_that_chooses_the_resolution_preset_while_a_profile_sets_a_target_is_refused() {
    let refused = files("[profile.default]\ntarget = \"1440p\"\n", PRESET)
        .expect_err("two inputs for the resolution preset");

    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("`Resolution`")
            && refused[0].contains("display profile `default`")
            && refused[0].contains("emulators/cemu.toml:1"),
        "{refused:?}"
    );
}

#[test]
fn the_same_enable_is_fine_with_a_profile_that_sets_no_target_or_none_at_all() {
    files("[profile.default]\naspect = \"native\"\n", PRESET).expect("no target set");
    files("", PRESET).expect("no profile");
    // Another category is the user's own.
    files(
        "[profile.default]\ntarget = \"1440p\"\n",
        "enable = [{ name = \"P\", presets = { Shadows = \"High\" } }]\n",
    )
    .expect("another category");
}
