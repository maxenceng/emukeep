//! The pad ids Azahar's `qt-config.ini` holds, read and rewritten, with the config Azahar itself
//! wrote (the codec fixture) in the fixture home of its Flatpak.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, AzaharAdapter, Host, Install, StoredBinding, StoredId};
use support::homes::Home;
use support::pads::{DS4_BLUETOOTH, DS4_USB, fix_to, pad};

struct Setup {
    _home: Home,
    adapter: AzaharAdapter,
    install: Install,
}

fn setup() -> Setup {
    let home = Home::from_fixture("azahar-flatpak");
    let adapter = AzaharAdapter::new("azahar", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    let real = support::fixtures().join("codec/machine/azahar/qt-config.ini");
    fs::copy(real, &install.files["qt-config.ini"]).expect("copy the real config");
    Setup {
        _home: home,
        adapter,
        install,
    }
}

impl Setup {
    fn found(&self) -> Vec<StoredBinding> {
        self.adapter
            .bindings(&self.install)
            .expect("bindings")
            .found
    }

    fn text(&self) -> String {
        fs::read_to_string(&self.install.files["qt-config.ini"]).expect("read")
    }
}

#[test]
fn the_pad_of_a_profile_is_one_binding_and_a_keyboard_profile_has_none() {
    let setup = setup();

    let found = setup.found();

    // Profile 1 holds the pad; profile 2 is on the keyboard.
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].place, "[Controls] profiles\\1");
    assert_eq!(found[0].written, format!("guid:{DS4_BLUETOOTH},port:0"));
    assert!(matches!(found[0].id, StoredId::Guid(_)));
    assert!(found[0].uses > 15, "{}", found[0].uses);
}

#[test]
fn the_profile_in_use_is_the_console_s_player_and_another_is_a_saved_one() {
    let setup = setup();
    // `profile=1` is the second profile, which is on the keyboard: the pad's is saved.
    assert_eq!(setup.found()[0].slot, None);
    let in_use = setup.text().replace("\nprofile=1\n", "\nprofile=0\n");
    fs::write(&setup.install.files["qt-config.ini"], in_use).expect("write");

    assert_eq!(setup.found()[0].slot, Some(0));
}

#[test]
fn a_profile_index_left_at_its_default_is_the_first_profile() {
    let setup = setup();
    let text = setup
        .text()
        .replace("profile\\default=false", "profile\\default=true");
    fs::write(&setup.install.files["qt-config.ini"], text).expect("write");

    assert_eq!(setup.found()[0].slot, Some(0));
}

#[test]
fn fixing_rewrites_every_input_of_the_profile_and_keeps_every_other_byte() {
    let setup = setup();
    let found = setup.found();
    let pads = [pad(DS4_USB, "PS4 Controller")];
    let fix = fix_to(&setup.adapter, &setup.install, &found[0], &pads, &[0]);

    let staged = setup
        .adapter
        .stage_binding_fixes(&setup.install, &[fix])
        .expect("staged");

    assert_eq!(staged.len(), 1);
    let expected = setup.text().replace(DS4_BLUETOOTH, DS4_USB);
    assert_eq!(
        String::from_utf8(staged[0].bytes.clone()).expect("UTF-8"),
        expected
    );
}

#[test]
fn a_second_identical_pad_is_the_next_port_of_the_same_guid() {
    let setup = setup();
    let found = setup.found();
    let pads = [
        pad(DS4_USB, "PS4 Controller"),
        pad(DS4_USB, "PS4 Controller"),
    ];
    let fix = fix_to(&setup.adapter, &setup.install, &found[0], &pads, &[1]);

    let staged = setup
        .adapter
        .stage_binding_fixes(&setup.install, &[fix])
        .expect("staged");

    let text = String::from_utf8(staged[0].bytes.clone()).expect("UTF-8");
    assert!(text.contains(&format!(
        "profiles\\1\\button_a=\"button:1,engine:sdl,guid:{DS4_USB},port:1\""
    )));
}

#[test]
fn a_games_own_config_is_not_read_for_pads_as_azahar_reads_controls_from_the_global_config_only() {
    let setup = setup();
    let before = setup.found();
    // `ConfigureInput` is not in the per-game dialog, and `QtConfig::ReadValues` reads
    // `[Controls]` only for the global config, so a profile in a game's file is never used.
    let global = fs::read_to_string(&setup.install.files["qt-config.ini"]).expect("read");
    let game = setup.install.files["qt-config.ini"]
        .with_file_name("custom")
        .join("0004000000033500.ini");
    fs::write(&game, global).expect("write the game's config");

    let after = setup.found();

    assert_eq!(after, before);
    assert!(after.iter().all(|binding| binding.file != game));
}
