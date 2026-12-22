//! The pad ids Ryubing's `Config.json`, its per-game copies and its saved profiles hold, read and
//! rewritten, with the configs EmuDeck's Ryubing wrote (the codec fixtures) in the fixture home
//! of a native install.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, Install, RyubingAdapter, StoredBinding, StoredId};
use support::homes::Home;
use support::pads::{fix_to, pad};
use support::ryubing::{CONFIG, GAME, build_native, native};

/// Steam's virtual pad, as the EmuDeck fixtures hold it.
const STEAM_VIRTUAL: &str = "0-00000003-28de-0000-ff11-000001000000";
/// A DualShock 4 over USB, and the id Ryubing writes for it.
const DS4_USB: &str = "03003412 4c050000cc09000000016800";
const DS4_USB_ID: &str = "0-00000003-054c-0000-cc09-000000016800";

struct Setup {
    home: Home,
    adapter: RyubingAdapter,
    install: Install,
}

fn setup(version: &str) -> Setup {
    let home = Home::from_fixture("ryubing-native");
    build_native(&home, version);
    let adapter = native(&home);
    let install = adapter.installs().remove(0);
    let emudeck = support::fixtures().join("codec/emudeck/ryujinx");
    fs::copy(emudeck.join("Config.json"), &install.files["Config.json"]).expect("copy");
    let profiles = home.path().join(CONFIG).join("profiles/controller");
    fs::create_dir_all(&profiles).expect("create");
    fs::copy(emudeck.join("Deck.json"), profiles.join("Deck.json")).expect("copy");
    Setup {
        home,
        adapter,
        install,
    }
}

impl Setup {
    fn root(&self) -> PathBuf {
        self.home.path().join(CONFIG)
    }

    fn global(&self) -> PathBuf {
        self.install.files["Config.json"].clone()
    }

    fn found(&self) -> Vec<StoredBinding> {
        self.adapter
            .bindings(&self.install)
            .expect("bindings")
            .found
    }

    fn at(&self, file: &str, place: &str) -> StoredBinding {
        let found = self.found();
        found
            .iter()
            .find(|binding| binding.file.ends_with(file) && binding.place == place)
            .unwrap_or_else(|| panic!("no binding at {place} of {file}: {found:#?}"))
            .clone()
    }
}

#[test]
fn both_places_the_global_config_holds_an_id_are_bindings_of_the_players_slot() {
    let setup = setup("1.4.0");

    let config = setup.at("Ryujinx/Config.json", "input_config[0]");
    let assigned = setup.at(
        "Ryujinx/Config.json",
        "player_input_assignments[0].devices[0]",
    );

    assert_eq!(config.slot, Some(0));
    assert_eq!(config.written, STEAM_VIRTUAL);
    assert!(matches!(config.id, StoredId::Guid(_)));
    assert_eq!(assigned.slot, Some(0));
    assert_eq!(assigned.written, STEAM_VIRTUAL);
}

#[test]
fn a_per_game_copy_is_read_only_when_it_has_its_own_input() {
    let setup = setup("1.4.0");
    let games = setup.root().join("games");
    let own = games.join(GAME);
    fs::create_dir_all(&own).expect("create");
    let real = support::fixtures().join("codec/emudeck/ryujinx/Config.json");
    fs::copy(&real, own.join("Config.json")).expect("copy");
    let shared = games.join("0100000000010000");
    fs::create_dir_all(&shared).expect("create");
    let text = fs::read_to_string(&real).expect("read");
    fs::write(
        shared.join("Config.json"),
        text.replace(
            "\"use_input_global_config\": false",
            "\"use_input_global_config\": true",
        ),
    )
    .expect("write");

    let found = setup.found();

    let of_games: Vec<_> = found
        .iter()
        .filter(|binding| binding.file.starts_with(&games))
        .collect();
    assert_eq!(of_games.len(), 2, "{of_games:#?}");
    assert!(
        of_games
            .iter()
            .all(|binding| binding.file.starts_with(&own))
    );
    assert!(of_games.iter().all(|binding| binding.slot == Some(0)));
}

#[test]
fn a_saved_controller_profile_is_a_binding_with_no_slot() {
    let setup = setup("1.4.0");

    let profile = setup.at("profiles/controller/Deck.json", "id");

    assert_eq!(profile.slot, None);
    assert_eq!(profile.written, STEAM_VIRTUAL);
}

#[test]
fn a_keyboard_entry_is_not_a_pad_and_the_player_index_gives_the_slot() {
    let setup = setup("1.4.0");
    let text = fs::read_to_string(setup.global()).expect("read");
    fs::write(
        setup.global(),
        text.replace(
            "\"player_index\": \"Player1\",\n      \"enable",
            "\"player_index\": \"Player3\",\n      \"enable",
        )
        .replacen(
            "\"backend\": \"GamepadSDL3\"",
            "\"backend\": \"WindowKeyboard\"",
            1,
        ),
    )
    .expect("write");

    let found = setup.found();

    assert!(
        found
            .iter()
            .all(|binding| binding.place != "input_config[0]"),
        "{found:#?}"
    );
}

#[test]
fn a_joy_con_pair_id_is_a_pair_and_a_single_one_is_a_pad() {
    let setup = setup("1.4.0");
    let left = "0-00000005-057e-0000-0620-000000006800";
    let right = "0-00000005-057e-0000-0720-000000006800";
    let text = fs::read_to_string(setup.global()).expect("read");
    fs::write(
        setup.global(),
        text.replacen(STEAM_VIRTUAL, &format!("{left}_{right}"), 1)
            .replacen(STEAM_VIRTUAL, left, 1),
    )
    .expect("write");

    assert_eq!(
        setup.at("Ryujinx/Config.json", "input_config[0]").id,
        StoredId::JoyConPair
    );
    assert!(matches!(
        setup
            .at(
                "Ryujinx/Config.json",
                "player_input_assignments[0].devices[0]"
            )
            .id,
        StoredId::Guid(_)
    ));
}

#[test]
fn an_id_that_is_not_an_index_and_a_guid_is_one_that_cannot_be_read() {
    let setup = setup("1.4.0");
    let text = fs::read_to_string(setup.global()).expect("read");
    fs::write(
        setup.global(),
        text.replacen(STEAM_VIRTUAL, "keyboard-0", 1),
    )
    .expect("write");

    assert!(matches!(
        setup.at("Ryujinx/Config.json", "input_config[0]").id,
        StoredId::Opaque(_)
    ));
}

#[test]
fn a_config_that_is_not_json_is_listed_as_unreadable_and_the_others_are_still_read() {
    let setup = setup("1.4.0");
    fs::write(setup.global(), "{ not json").expect("write");

    let bindings = setup.adapter.bindings(&setup.install).expect("bindings");

    assert_eq!(bindings.unreadable.len(), 1);
    assert_eq!(bindings.unreadable[0].file, setup.global());
    assert!(
        bindings
            .found
            .iter()
            .any(|binding| binding.file.ends_with("Deck.json"))
    );
}

#[test]
fn fixing_rewrites_every_place_that_holds_the_id_and_nothing_else() {
    let setup = setup("1.4.0");
    let original = fs::read_to_string(setup.global()).expect("read");
    let pads = [pad(&DS4_USB.replace(' ', ""), "PS4 Controller")];
    let fixes: Vec<_> = ["input_config[0]", "player_input_assignments[0].devices[0]"]
        .iter()
        .map(|place| {
            let binding = setup.at("Ryujinx/Config.json", place);
            fix_to(&setup.adapter, &setup.install, &binding, &pads, &[0])
        })
        .collect();

    let staged = setup
        .adapter
        .stage_binding_fixes(&setup.install, &fixes)
        .expect("staged");

    assert_eq!(staged.len(), 1);
    assert_eq!(
        String::from_utf8(staged[0].bytes.clone()).expect("UTF-8"),
        original.replace(STEAM_VIRTUAL, DS4_USB_ID)
    );
}

#[test]
fn a_1_3_3_config_keeps_its_sdl2_backend_and_never_gets_sdl3() {
    let setup = setup("1.3.3");
    let text = fs::read_to_string(setup.global()).expect("read");
    fs::write(setup.global(), text.replace("GamepadSDL3", "GamepadSDL2")).expect("write");
    let binding = setup.at("Ryujinx/Config.json", "input_config[0]");
    let pads = [pad(&DS4_USB.replace(' ', ""), "PS4 Controller")];
    let fix = fix_to(&setup.adapter, &setup.install, &binding, &pads, &[0]);

    let staged = setup
        .adapter
        .stage_binding_fixes(&setup.install, &[fix])
        .expect("staged");

    let written = String::from_utf8(staged[0].bytes.clone()).expect("UTF-8");
    assert!(written.contains("GamepadSDL2"));
    assert!(!written.contains("GamepadSDL3"));
    assert!(written.contains(DS4_USB_ID));
}

#[test]
fn the_form_of_an_id_follows_the_version_and_the_newest_form_is_taken_for_an_unknown_build() {
    let name_only = pad("190034124d795061644e616d65000000", "MyPadName");
    let id = |version: &str| {
        let setup = setup(version);
        setup
            .adapter
            .written_id(&setup.install, std::slice::from_ref(&name_only), &[0])
    };

    assert_eq!(
        id("1.3.3").as_deref(),
        Some("0-00000019-794d-6150-644e-616d65000000")
    );
    assert_eq!(
        id("1.4.0").as_deref(),
        Some("0-00000019-794d-5061-644e-616d65000000")
    );
    assert_eq!(
        id("9.9.9").as_deref(),
        Some("0-00000019-794d-5061-644e-616d65000000")
    );
}

#[test]
fn a_folder_of_games_or_profiles_that_cannot_be_listed_is_unreadable_and_not_empty() {
    use std::os::unix::fs::PermissionsExt;
    let setup = setup("1.4.0");
    let games = setup.root().join("games");
    let profiles = setup.root().join("profiles/controller");
    fs::create_dir_all(&games).expect("create");
    for folder in [&games, &profiles] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o000)).expect("chmod");
    }

    let bindings = setup.adapter.bindings(&setup.install).expect("bindings");

    for folder in [&games, &profiles] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    for folder in [&games, &profiles] {
        assert!(
            bindings.unreadable.iter().any(|file| file.file == *folder),
            "{folder:?}: {:?}",
            bindings.unreadable
        );
    }
}
