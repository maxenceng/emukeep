//! The pad positions RetroArch's `retroarch.cfg` holds, read with the config RetroArch wrote (the
//! codec fixture) in the fixture home of its Flatpak.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, Host, Install, RetroArchAdapter, StoredId};
use support::homes::Home;

fn setup() -> (Home, RetroArchAdapter, Install) {
    let home = Home::from_fixture("retroarch-flatpak");
    let adapter = RetroArchAdapter::new("retroarch", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    let real = support::fixtures().join("codec/machine/retroarch/retroarch.cfg");
    fs::copy(real, &install.files["retroarch.cfg"]).expect("copy the real config");
    (home, adapter, install)
}

#[test]
fn each_player_up_to_the_users_the_config_allows_has_the_position_of_its_pad() {
    let (_home, adapter, install) = setup();

    let found = adapter.bindings(&install).expect("bindings").found;

    // The real file has 16 players and `input_max_users = "5"`.
    assert_eq!(found.len(), 5, "{found:#?}");
    assert_eq!(found[0].place, "input_player1_joypad_index");
    assert_eq!(found[0].slot, Some(0));
    assert_eq!(found[0].id, StoredId::Index(0));
    assert_eq!(found[4].slot, Some(4));
    assert_eq!(found[4].id, StoredId::Index(4));
}

#[test]
fn a_player_with_no_pad_and_a_player_past_the_users_are_no_binding() {
    let (_home, adapter, install) = setup();
    let text = fs::read_to_string(&install.files["retroarch.cfg"]).expect("read");
    fs::write(
        &install.files["retroarch.cfg"],
        text.replace(
            "input_player2_joypad_index = \"1\"",
            "input_player2_joypad_index = \"-1\"",
        )
        .replace("input_max_users = \"5\"", "input_max_users = \"2\""),
    )
    .expect("write");

    let found = adapter.bindings(&install).expect("bindings").found;

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].slot, Some(0));
}

#[test]
fn the_position_of_a_pad_is_never_written() {
    let (_home, adapter, install) = setup();

    assert_eq!(adapter.written_id(&install, &[], &[0]), None);
    assert!(adapter.stage_binding_fixes(&install, &[]).is_err());
}
