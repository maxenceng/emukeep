//! `apply` on Cemu's fixture home after a pad has gone: Cemu gives a game a controller for every
//! profile with a `<type>`, so a player is unplugged by a profile with none.

mod support;

use emukeep_core::adapters::{Adapter, CemuAdapter, Host};
use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const PROFILES: &str = ".config/Cemu/controllerProfiles";
const EMPTY: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n</emulated_controller>\n";

fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some((0..count).map(ds4).collect()),
        docked: false,
    }
}

fn cemu(intent: &str) -> Fixture {
    let fixture = machine("cemu-native", "cemu", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

fn profile(fixture: &Fixture, slot: usize) -> String {
    fixture
        .home
        .read(&format!("{PROFILES}/controller{slot}.xml"))
}

#[test]
fn a_player_whose_pad_has_gone_is_unplugged_and_has_the_whole_profile_back_with_the_pad() {
    let fixture = cemu("[layout.wiiu]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let plugged = profile(&fixture, 1);

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(profile(&fixture, 1), EMPTY);
    assert!(profile(&fixture, 0).contains("<type>Wii U GamePad</type>"));
    assert!(
        !fixture
            .home
            .path()
            .join(format!("{PROFILES}/controller2.xml"))
            .exists(),
        "a missing profile stays missing"
    );

    run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(profile(&fixture, 1), plugged);
}

const KEYBOARD: &str = "\t<controller>\n\t\t<api>Keyboard</api>\n\t\t<uuid>keyboard</uuid>\n\t\t<mappings>\n\t\t\t<entry>\n\t\t\t\t<mapping>1</mapping>\n\t\t\t\t<button>65</button>\n\t\t\t</entry>\n\t\t</mappings>\n\t</controller>\n";

fn write(fixture: &Fixture, slot: usize, text: &str) {
    let path = fixture.home.path().join(PROFILES);
    std::fs::create_dir_all(&path).expect("the profiles folder");
    std::fs::write(path.join(format!("controller{slot}.xml")), text).expect("write a profile");
}

#[test]
fn a_keyboard_player_and_a_mixed_one_are_left_byte_for_byte() {
    let fixture = cemu("[layout.wiiu]\n");
    run(&fixture, &pads_of(3), Flags::default());
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n\t<type>Wii U Pro Controller</type>\n";
    let keyboard = format!("{head}{KEYBOARD}</emulated_controller>\n");
    let mixed = profile(&fixture, 2).replace(
        "</emulated_controller>",
        &format!("{KEYBOARD}</emulated_controller>"),
    );
    // A motion server with buttons of its own is a device of the user's.
    let server = keyboard.replace("<api>Keyboard</api>", "<api>DSUController</api>");
    write(&fixture, 1, &keyboard);
    write(&fixture, 2, &mixed);
    write(&fixture, 3, &server);

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(profile(&fixture, 1), keyboard);
    assert_eq!(profile(&fixture, 2), mixed);
    assert_eq!(profile(&fixture, 3), server);
}

#[test]
fn the_motion_server_the_layout_writes_does_not_keep_a_player_plugged_in_up_to_the_fourth() {
    let fixture = cemu("[layout.wiiu]\nmotion = \"dsu\"\n");
    run(&fixture, &pads_of(4), Flags::default());
    let before = profile(&fixture, 2);

    let report = run(&fixture, &pads_of(3), Flags::default());

    assert_eq!(profile(&fixture, 3), EMPTY);
    assert_eq!(profile(&fixture, 2), before);
    assert_eq!(
        unplugged(&report.targets[0].changes),
        [(4, None)],
        "{report:?}"
    );
}

#[test]
fn line_ends_are_kept() {
    let fixture = cemu("[layout.wiiu]\n");
    run(&fixture, &pads_of(2), Flags::default());
    write(&fixture, 1, &profile(&fixture, 1).replace('\n', "\r\n"));

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(profile(&fixture, 1), EMPTY.replace('\n', "\r\n"));
}

#[test]
fn with_no_pad_and_with_a_system_not_named_no_player_is_unplugged() {
    let fixture = cemu("[layout.wiiu]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let before = profile(&fixture, 1);
    for none in [Some(Vec::new()), None] {
        let none = Pads {
            pads: none,
            docked: false,
        };
        run(&fixture, &none, Flags::default());
        assert_eq!(profile(&fixture, 1), before);
    }
    for intent in ["[hotkeys]\n", ""] {
        fixture.intent_file("emukeep.toml", intent);
        run(&fixture, &pads_of(1), Flags::default());
        assert_eq!(profile(&fixture, 1), before, "{intent}");
    }
}

fn unplugged(changes: &[Change]) -> Vec<(usize, Option<&str>)> {
    changes
        .iter()
        .filter_map(|change| match change {
            Change::Unplugged { player, game, .. } => Some((*player, game.as_deref())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_dry_run_names_the_player_and_a_second_run_writes_nothing() {
    let fixture = cemu("[layout.wiiu]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let before = profile(&fixture, 1);
    let dry = Flags {
        dry_run: true,
        force: false,
    };

    let planned = run(&fixture, &pads_of(1), dry);
    assert_eq!(profile(&fixture, 1), before);
    let done = run(&fixture, &pads_of(1), Flags::default());
    let again = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(unplugged(&planned.targets[0].changes), [(2, None)]);
    assert_eq!(unplugged(&done.targets[0].changes), [(2, None)]);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_of_its_own_layout_no_longer_selects_the_profile_of_an_unplugged_player() {
    let fixture = cemu("[layout.wiiu]\n[layout.wiiu.game.00050000101c9500]\na = \"south\"\n");
    let game = ".config/Cemu/gameProfiles/00050000101c9500.ini";
    run(&fixture, &pads_of(2), Flags::default());
    let selected = "controller2 = emukeep-wiiu-00050000101c9500-2";
    let plugged = fixture.home.read(game);
    assert!(plugged.contains(selected), "{plugged}");

    let report = run(&fixture, &pads_of(1), Flags::default());

    let text = fixture.home.read(game);
    assert!(!text.contains("controller2"), "{text}");
    assert!(
        text.contains("controller1 = emukeep-wiiu-00050000101c9500"),
        "{text}"
    );
    assert!(
        unplugged(&report.targets[0].changes).contains(&(2, Some("00050000101c9500"))),
        "{report:?}"
    );
    // A profile of the user's own stays.
    let own = text.replace("[Controller]\n", "[Controller]\ncontroller3 = mine\n");
    std::fs::write(fixture.home.path().join(game), &own).expect("write the game profile");
    run(&fixture, &pads_of(1), Flags::default());
    assert_eq!(fixture.home.read(game), own);

    run(&fixture, &pads_of(2), Flags::default());
    assert!(fixture.home.read(game).contains(selected));
}

#[test]
fn an_unplugged_player_has_no_binding_left_to_judge() {
    let fixture = cemu("[layout.wiiu]\n");
    let slots = |fixture: &Fixture| {
        let adapter = CemuAdapter::new(
            "cemu",
            Host {
                path: vec![fixture.home.path().join("usr/bin")],
                flatpak_system: None,
                ..Host::at(fixture.home.path())
            },
        );
        let install = adapter.installs().remove(0);
        let found = adapter.bindings(&install).expect("bindings").found;
        found.iter().filter_map(|b| b.slot).collect::<Vec<_>>()
    };
    run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(slots(&fixture), [0, 1]);

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(slots(&fixture), [0]);
}
