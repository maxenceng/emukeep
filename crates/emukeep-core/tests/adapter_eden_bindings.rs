//! The pad ids Eden's `qt-config.ini` and saved input profiles hold, read and rewritten, with the
//! config Eden itself wrote (the codec fixture) in the fixture home of its Flatpak.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, EdenAdapter, Host, Install, StoredBinding, StoredId};
use support::homes::Home;
use support::pads::{DS4_USB, fix_to, pad};

/// The DualShock 4 over Bluetooth, with the CRC zeroed as Eden writes it.
const DS4_BLUETOOTH: &str = "050000004c050000cc09000000006800";
/// The same pad over USB, as Eden writes it.
const DS4_USB_EDEN: &str = "030000004c050000cc09000000016800";

struct Setup {
    _home: Home,
    adapter: EdenAdapter,
    install: Install,
}

fn setup() -> Setup {
    let home = Home::from_fixture("eden-flatpak");
    let adapter = EdenAdapter::new("eden", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    let real = support::fixtures().join("codec/machine/eden/qt-config.ini");
    fs::copy(real, &install.files["qt-config.ini"]).expect("copy the real config");
    Setup {
        _home: home,
        adapter,
        install,
    }
}

impl Setup {
    fn config(&self) -> PathBuf {
        self.install.files["qt-config.ini"].clone()
    }

    fn found(&self) -> Vec<StoredBinding> {
        self.adapter
            .bindings(&self.install)
            .expect("bindings")
            .found
    }
}

#[test]
fn a_players_pad_is_one_binding_however_many_buttons_name_it() {
    let setup = setup();

    let found = setup.found();

    let player = found
        .iter()
        .find(|binding| binding.file == setup.config() && binding.slot == Some(0))
        .expect("player 1's binding");
    assert_eq!(player.written, format!("guid:{DS4_BLUETOOTH},port:0"));
    assert!(matches!(player.id, StoredId::Guid(_)));
    assert!(player.uses > 20, "{} entries", player.uses);
    assert_eq!(
        found
            .iter()
            .filter(|binding| binding.file == setup.config() && binding.slot == Some(0))
            .count(),
        1
    );
}

#[test]
fn a_keyboard_player_has_no_pad_binding() {
    let setup = setup();

    // The real config has player 2 on the keyboard.
    assert!(setup.found().iter().all(|binding| binding.slot != Some(1)));
}

#[test]
fn a_key_left_at_its_default_is_not_counted_as_the_pad_it_names() {
    let setup = setup();
    let uses = |setup: &Setup| {
        setup
            .found()
            .iter()
            .find(|binding| binding.file == setup.config() && binding.slot == Some(0))
            .map(|binding| binding.uses)
            .expect("player 1")
    };
    let before = uses(&setup);
    let text = fs::read_to_string(setup.config()).expect("read");
    // Qt reads a line whose `\default` is true as the default, and not as what it says.
    fs::write(
        setup.config(),
        text.replace(
            "player_0_button_a\\default=false",
            "player_0_button_a\\default=true",
        ),
    )
    .expect("write");

    assert_eq!(uses(&setup), before - 1);
}

#[test]
fn a_saved_input_profile_is_a_binding_with_no_slot() {
    let setup = setup();

    let found = setup.found();

    let profile = found
        .iter()
        .find(|binding| binding.file.ends_with("input/Handheld.ini"))
        .expect("the profile's binding");
    assert_eq!(profile.slot, None);
    assert_eq!(profile.written, format!("guid:{DS4_BLUETOOTH},port:0"));
}

#[test]
fn fixing_rewrites_the_guid_and_the_port_of_every_button_and_keeps_every_other_byte() {
    let setup = setup();
    let original = fs::read_to_string(setup.config()).expect("read");
    let found = setup.found();
    let player = found
        .iter()
        .find(|binding| binding.file == setup.config() && binding.slot == Some(0))
        .expect("player 1");
    let pads = [pad(DS4_USB, "PS4 Controller")];
    let fix = fix_to(&setup.adapter, &setup.install, player, &pads, &[0]);

    let staged = setup
        .adapter
        .stage_binding_fixes(&setup.install, &[fix])
        .expect("staged");

    assert_eq!(staged.len(), 1);
    let expected = original.replace(
        &format!("guid:{DS4_BLUETOOTH}"),
        &format!("guid:{DS4_USB_EDEN}"),
    );
    // Eden wrote the same guid in every button, and nothing else changes.
    assert_eq!(
        String::from_utf8(staged[0].bytes.clone()).expect("UTF-8"),
        expected
    );
    assert_eq!(staged[0].original, original.as_bytes());
}

#[test]
fn a_second_identical_pad_gets_the_next_port() {
    let setup = setup();
    let found = setup.found();
    let player = found
        .iter()
        .find(|b| b.slot == Some(0) && b.file == setup.config())
        .expect("player 1");
    let pads = [
        pad(DS4_USB, "PS4 Controller"),
        pad(DS4_USB, "PS4 Controller"),
    ];
    let fix = fix_to(&setup.adapter, &setup.install, player, &pads, &[1]);

    let staged = setup
        .adapter
        .stage_binding_fixes(&setup.install, &[fix])
        .expect("staged");

    let text = String::from_utf8(staged[0].bytes.clone()).expect("UTF-8");
    assert!(text.contains(&format!(
        "player_0_button_a=\"engine:sdl,port:1,guid:{DS4_USB_EDEN},button:1\""
    )));
}

/// The `custom/<title id>.ini` Eden writes for a game that has its own input for player 1: the
/// keys the real config holds for that player, with the profile the game names set (empty is the
/// global input, as Eden writes it for a player that has none of its own).
fn write_game(setup: &Setup, title: &str, profile: &str) -> PathBuf {
    let real = fs::read_to_string(support::fixtures().join("codec/machine/eden/qt-config.ini"))
        .expect("read the real config");
    let mut text = String::from("[Controls]\n");
    for line in real.lines().filter(|line| line.starts_with("player_0_")) {
        if line.starts_with("player_0_profile_name") {
            continue;
        }
        text.push_str(line);
        text.push('\n');
    }
    let default = profile.is_empty();
    text.push_str(&format!("player_0_profile_name\\default={default}\n"));
    text.push_str(&format!("player_0_profile_name={profile}\n"));
    let path = setup
        .config()
        .with_file_name("custom")
        .join(format!("{title}.ini"));
    fs::write(&path, text).expect("write the game's config");
    path
}

#[test]
fn a_games_own_input_is_a_binding_of_its_player() {
    let setup = setup();
    let game = write_game(&setup, "0100ABCD00000000", "Deck");

    let found = setup.found();

    let own = found
        .iter()
        .find(|binding| binding.file == game)
        .expect("the game's binding");
    assert_eq!(own.slot, Some(0));
    assert_eq!(own.written, format!("guid:{DS4_BLUETOOTH},port:0"));
}

#[test]
fn a_game_on_the_global_input_is_not_listed() {
    let setup = setup();
    let game = write_game(&setup, "0100ABCD00000000", "");

    assert!(setup.found().iter().all(|binding| binding.file != game));
}

#[test]
fn fixing_a_games_own_input_keeps_every_other_byte_and_the_global_config() {
    let setup = setup();
    let game = write_game(&setup, "0100ABCD00000000", "Deck");
    let config = fs::read(setup.config()).expect("read");
    let before = fs::read_to_string(&game).expect("read");
    let binding = setup
        .found()
        .into_iter()
        .find(|binding| binding.file == game)
        .expect("the game's binding");
    let pads = [pad(DS4_USB, "PS4 Controller")];

    let staged = setup
        .adapter
        .stage_binding_fixes(
            &setup.install,
            &[fix_to(
                &setup.adapter,
                &setup.install,
                &binding,
                &pads,
                &[0],
            )],
        )
        .expect("stage");

    assert_eq!(staged.len(), 1);
    assert_eq!(staged[0].path, game);
    assert_eq!(
        String::from_utf8(staged[0].bytes.clone()).expect("UTF-8"),
        before.replace(
            &format!("guid:{DS4_BLUETOOTH}"),
            &format!("guid:{DS4_USB_EDEN}")
        )
    );
    assert_eq!(fs::read(setup.config()).expect("read"), config);
}

#[test]
fn a_games_config_that_cannot_be_read_is_unreadable_and_not_missing() {
    let setup = setup();
    let game = setup
        .config()
        .with_file_name("custom")
        .join("0100ABCD00000000.ini");
    fs::create_dir(&game).expect("a directory where the file should be");

    let bindings = setup.adapter.bindings(&setup.install).expect("bindings");

    assert!(
        bindings.unreadable.iter().any(|file| file.file == game),
        "{:?}",
        bindings.unreadable
    );
}
