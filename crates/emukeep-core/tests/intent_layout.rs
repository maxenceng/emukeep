//! Loading layouts, the hotkey set and the player order: what is refused when the intent loads.

use emukeep_core::intent::{
    AdapterKind, Element, Hotkey, Intent, Motion, NativeKey, Problem, SemanticEntry, TargetCatalog,
    load,
};

/// Knows dolphin as an emulator, with the 6-character game ids it takes.
struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        (target == "dolphin").then_some(AdapterKind::Emulator)
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }

    fn layout_game_id_problem(&self, system: &str, id: &str) -> Option<String> {
        (system == "gamecube" && id.len() != 6).then(|| format!("`{id}` is not a Game ID"))
    }

    fn layout_motion_problem(&self, system: &str, motion: Motion) -> Option<String> {
        (system == "wii" && motion == Motion::Dsu).then(|| {
            "dolphin cannot read motion from \"dsu\": expected \"pad\", \"off\"".to_owned()
        })
    }
}

fn load_toml(text: &str) -> Result<Intent, Vec<Problem>> {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("emukeep.toml"), text).expect("write emukeep.toml");
    load(dir.path(), &FakeCatalog)
}

fn problems(text: &str) -> Vec<String> {
    match load_toml(text) {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn an_unknown_control_is_refused_naming_the_systems_controls() {
    let found = problems("[layout.gamecube]\nturbo = \"south\"\n");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with(
            "emukeep.toml:2: `turbo` is not a control of `gamecube`: expected a, b, x, y, z,"
        ),
        "{found:?}"
    );
}

#[test]
fn an_unknown_system_is_refused_naming_the_systems() {
    let found = problems("[layout.dreamcast]\na = \"south\"\n");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("`dreamcast` is not a system with a layout: expected gamecube, wii,"),
        "{found:?}"
    );
}

#[test]
fn a_stick_control_takes_a_whole_stick_and_a_button_control_none() {
    let found = problems("[layout.gamecube]\nmain_stick = \"south\"\na = \"left_stick\"\n");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("`main_stick` is a stick: expected left_stick or right_stick"));
    assert!(found[1].contains("`a` is a button"));
}

#[test]
fn an_unknown_family_is_refused_naming_the_valid_ones() {
    let found = problems("[layout.gamecube.family.sega]\na = \"south\"\n");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(
            "`sega` is not a family of pads: expected playstation, xbox, nintendo, steam, or a vendor and product such as 054c:09cc"
        ),
        "{found:?}"
    );
}

#[test]
fn a_family_by_vendor_and_product_is_taken() {
    let intent = load_toml("[layout.gamecube.family.\"054c:09cc\"]\na = \"east\"\n")
        .expect("a vendor and product names a family");

    assert!(intent.layouts()[0].families.contains_key("054c:09cc"));
}

#[test]
fn an_unknown_control_in_a_family_or_game_override_is_refused() {
    let found = problems(
        "[layout.gamecube.family.xbox]\nturbo = \"south\"\n[layout.gamecube.game.GALE01]\nrapid = \"east\"\n",
    );

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("`turbo` is not a control of `gamecube`"));
    assert!(found[1].contains("`rapid` is not a control of `gamecube`"));
}

#[test]
fn a_game_id_the_target_would_not_take_is_refused_with_its_reason() {
    let found = problems("[layout.gamecube.game.GAL]\na = \"east\"\n");

    assert_eq!(
        found,
        ["emukeep.toml:1: game `GAL` of layout `gamecube`: `GAL` is not a Game ID"]
    );
}

#[test]
fn a_layout_with_every_kind_of_override_loads() {
    let intent = load_toml(
        "[layout.gamecube]\nnintendo = \"labels\"\nkeep_keyboard = true\na = \"east\"\nmain_stick = \"right_stick\"\n\
         [layout.gamecube.family.steam]\nz = \"paddle1\"\n[layout.gamecube.game.GALE01]\nz = \"l1\"\n",
    )
    .expect("loads");

    let gamecube = &intent.layouts()[0];
    assert_eq!(gamecube.controls["a"], Element::East);
    assert_eq!(gamecube.families["steam"].controls["z"], Element::Paddle1);
    assert_eq!(gamecube.games["GALE01"].controls["z"], Element::L1);
    assert_eq!(gamecube.keep_keyboard, Some(true));
}

#[test]
fn a_hotkey_set_overrides_one_action_and_keeps_the_others_unset() {
    let intent = load_toml("[hotkeys]\nquit = [\"back\", \"guide\"]\n").expect("loads");

    let hotkeys = intent.hotkeys().expect("a hotkey set");
    assert_eq!(
        hotkeys.combos.get(&Hotkey::Quit),
        Some(&vec![Element::Back, Element::Guide])
    );
    assert_eq!(hotkeys.combos.len(), 1);
}

#[test]
fn an_empty_hotkeys_table_is_a_hotkey_set_of_the_defaults() {
    let intent = load_toml("[hotkeys]\n").expect("loads");

    assert!(intent.hotkeys().expect("a hotkey set").combos.is_empty());
}

#[test]
fn an_unknown_action_or_element_in_a_combo_is_refused() {
    let found = problems("[hotkeys]\nteleport = [\"back\"]\nquit = [\"back\", \"cross\"]\n");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].contains(
            "`teleport` is not a hotkey: expected quit, menu, save_state, load_state, next_slot, previous_slot, fast_forward"
        ),
        "{found:?}"
    );
    assert!(
        found[1].contains("`quit` has `cross`: expected an SDL3 positional element"),
        "{found:?}"
    );
}

#[test]
fn a_combo_that_is_empty_or_not_a_list_or_holds_a_stick_is_refused() {
    let found = problems(
        "[hotkeys]\nquit = []\nmenu = \"back\"\nsave_state = [\"back\", \"left_stick\"]\n",
    );

    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].contains("`quit` is empty: a combo holds at least one button"));
    assert!(found[1].contains("`menu` must be a list of elements"));
    assert!(found[2].contains("`save_state` has `left_stick`"));
}

#[test]
fn the_player_order_names_families_and_may_be_empty() {
    let intent = load_toml("players = [\"playstation\", \"054c:09cc\"]\n").expect("loads");
    assert_eq!(intent.players(), ["playstation", "054c:09cc"]);

    let intent = load_toml("players = []\n").expect("loads");
    assert!(intent.players().is_empty());
}

#[test]
fn a_player_that_is_not_a_family_is_refused() {
    let found = problems("players = [\"ds4\"]\n");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`ds4` is not a family of pads: expected playstation"));
}

#[test]
fn a_motion_source_is_read_for_the_layout_a_family_and_a_game() {
    let intent = load_toml(
        "[layout.switch]\nmotion = \"dsu\"\n[layout.switch.family.playstation]\nmotion = \"pad\"\n[layout.switch.game.0100000000010000]\nmotion = \"off\"\na = \"south\"\n[layout.wii]\nmotion = \"pad\"\n[layout.3ds]\nmotion = \"off\"\n",
    )
    .expect("loads");

    let switch = &intent.layouts()[0];
    assert_eq!(switch.motion, Some(Motion::Dsu));
    assert_eq!(switch.families["playstation"].motion, Some(Motion::Pad));
    assert_eq!(switch.games["0100000000010000"].motion, Some(Motion::Off));
    assert_eq!(
        switch.games["0100000000010000"].controls["a"],
        Element::South
    );
    assert!(switch.names_motion());
    assert_eq!(intent.layouts()[1].motion, Some(Motion::Pad));
}

#[test]
fn motion_on_a_system_with_none_is_refused_naming_the_systems_that_have_it() {
    for text in [
        "[layout.gamecube]\nmotion = \"pad\"\n",
        "[layout.ps2.family.xbox]\nmotion = \"off\"\n",
    ] {
        let found = problems(text);

        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("has no motion: a motion source is for wii, wiiu, switch, 3ds"),
            "{found:?}"
        );
    }
}

#[test]
fn an_unknown_source_or_one_an_emulator_of_the_system_cannot_read_is_refused() {
    let unknown = problems("[layout.wiiu]\nmotion = \"gyro\"\n");
    assert!(
        unknown[0].contains("\"pad\", \"dsu\" or \"off\""),
        "{unknown:?}"
    );

    let unread = problems("[layout.wii.game.RMGE01]\nmotion = \"dsu\"\n");
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert!(
        unread[0].contains("dolphin cannot read motion from \"dsu\": expected \"pad\", \"off\""),
        "{unread:?}"
    );
}
