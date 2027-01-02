mod support;

use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, EdenAdapter, Host, StoredBinding};
use support::apply::Flags;
use support::doctor::Fixture;
use support::eden::{GAME, GAME_LAYOUT, eden, pads_of};
use support::layouts::run;
use support::pads::{DS4_USB, fix_to, pad};

fn adapter(fixture: &Fixture) -> EdenAdapter {
    EdenAdapter::new(
        "eden",
        Host {
            path: vec![fixture.home.path().join("usr/bin")],
            flatpak_system: None,
            ..Host::at(fixture.home.path())
        },
    )
}

fn in_the_game(fixture: &Fixture) -> Vec<StoredBinding> {
    let adapter = adapter(fixture);
    let install = adapter.installs().remove(0);
    let game: PathBuf = fixture.home.path().join(GAME);
    adapter
        .bindings(&install)
        .expect("bindings")
        .found
        .into_iter()
        .filter(|binding| binding.file == game)
        .collect()
}

#[test]
fn a_games_file_with_the_layout_has_each_players_pad_and_the_unplugged_one_is_marked() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(2), Flags::default());
    let both: Vec<_> = in_the_game(&fixture)
        .iter()
        .map(|binding| (binding.slot, binding.unplugged))
        .collect();
    assert_eq!(both, [(Some(0), false), (Some(1), false)]);

    run(&fixture, &pads_of(1), Flags::default());

    let one: Vec<_> = in_the_game(&fixture)
        .iter()
        .map(|binding| (binding.slot, binding.unplugged))
        .collect();
    assert_eq!(one, [(Some(0), false), (Some(1), true)]);
}

#[test]
fn fixing_a_games_pad_keeps_the_form_of_every_other_byte() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(1), Flags::default());
    let before = fixture.home.read(GAME);
    let adapter = adapter(&fixture);
    let install = adapter.installs().remove(0);
    let found = in_the_game(&fixture).remove(0);
    let pads = [pad(DS4_USB, "PS4 Controller")];
    let fix = fix_to(&adapter, &install, &found, &pads, &[0]);

    let staged = adapter
        .stage_binding_fixes(&install, &[fix])
        .expect("staged");

    let after = String::from_utf8(staged[0].bytes.clone()).expect("UTF-8");
    assert_ne!(after, before);
    assert_eq!(after.lines().count(), before.lines().count());
    assert!(
        after.contains("guid:030000004c050000cc09000000016800"),
        "{after}"
    );
}
