//! The pad ids Dolphin's pad configs and saved profiles hold, read and rewritten, from the
//! fixture home of a Flatpak whose files Dolphin wrote.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, DolphinAdapter, Host, Install, StoredBinding, StoredId};
use support::homes::Home;
use support::pads::{fix_to, pad};

const DS4: &str = "03008fe54c050000cc09000000006800";
const DECK: &str = "03000000de280000ff11000001000000";

fn setup() -> (Home, DolphinAdapter, Install) {
    let home = Home::from_fixture("dolphin-flatpak");
    let adapter = DolphinAdapter::new("dolphin", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    (home, adapter, install)
}

fn config(home: &Home) -> std::path::PathBuf {
    home.path()
        .join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu")
}

fn find<'a>(found: &'a [StoredBinding], file: &str, place: &str) -> &'a StoredBinding {
    found
        .iter()
        .find(|binding| binding.file.ends_with(file) && binding.place == place)
        .unwrap_or_else(|| panic!("no binding at {place} of {file}: {found:#?}"))
}

#[test]
fn each_players_device_of_the_gc_and_wii_pad_configs_is_a_binding_of_its_slot() {
    let (_home, adapter, install) = setup();

    let bindings = adapter.bindings(&install).expect("bindings");

    let first = find(&bindings.found, "GCPadNew.ini", "[GCPad1] Device");
    assert_eq!(first.slot, Some(0));
    assert_eq!(first.written, "SDL/0/PS4 Controller");
    assert_eq!(first.id, StoredId::Name("PS4 Controller".to_owned()));
    let fourth = find(&bindings.found, "WiimoteNew.ini", "[Wiimote4] Device");
    assert_eq!(fourth.slot, Some(3));
    assert_eq!(fourth.written, "SDL/3/Steam Deck Controller");
}

#[test]
fn the_balance_boards_device_is_not_a_players_and_another_backend_is_not_sdl() {
    let (home, adapter, install) = setup();
    let wiimote = config(&home).join("WiimoteNew.ini");
    let text = fs::read_to_string(&wiimote).expect("read");
    fs::write(
        &wiimote,
        text.replace(
            "[Wiimote2]\nDevice = SDL/1/Steam Deck Controller",
            "[Wiimote2]\nDevice = evdev/0/Some Pad",
        ),
    )
    .expect("write");

    let bindings = adapter.bindings(&install).expect("bindings");

    assert!(
        bindings
            .found
            .iter()
            .all(|binding| !binding.place.contains("BalanceBoard"))
    );
    let other = find(&bindings.found, "WiimoteNew.ini", "[Wiimote2] Device");
    assert!(matches!(&other.id, StoredId::Opaque(why) if why.contains("evdev")));
}

#[test]
fn a_saved_profile_at_any_depth_of_profiles_has_a_binding_and_no_slot() {
    let (home, adapter, install) = setup();
    let nested = config(&home).join("Profiles/GCPad/Mine");
    fs::create_dir_all(&nested).expect("create");
    fs::copy(
        config(&home).join("Profiles/GCPad/GC_xbox_layout.ini"),
        nested.join("deeper.ini"),
    )
    .expect("copy");

    let bindings = adapter.bindings(&install).expect("bindings");

    let profile = find(&bindings.found, "GC_xbox_layout.ini", "[Profile] Device");
    assert_eq!(profile.slot, None);
    assert_eq!(profile.written, "SDL/0/Steam Deck Controller");
    find(&bindings.found, "Mine/deeper.ini", "[Profile] Device");
}

#[test]
fn section_and_key_names_are_read_without_case_and_the_last_device_wins() {
    let (home, adapter, install) = setup();
    let gc = config(&home).join("GCPadNew.ini");
    let text = fs::read_to_string(&gc).expect("read");
    fs::write(
        &gc,
        format!("{text}[gcpad1]\r\ndevice=SDL/0/Xbox 360 Controller\r\n"),
    )
    .expect("write");

    let bindings = adapter.bindings(&install).expect("bindings");

    let slot_0: Vec<_> = bindings
        .found
        .iter()
        .filter(|binding| binding.file.ends_with("GCPadNew.ini") && binding.slot == Some(0))
        .collect();
    assert_eq!(slot_0.len(), 1);
    assert_eq!(slot_0[0].written, "SDL/0/Xbox 360 Controller");
}

#[test]
fn fixing_a_drifted_device_rewrites_that_line_and_keeps_every_other_byte() {
    let (home, adapter, install) = setup();
    let gc = config(&home).join("GCPadNew.ini");
    let original = fs::read(&gc).expect("read");
    // The Deck's pad is connected after a DualShock 4 now: index 1 is index 0 of its name.
    let pads = [
        pad(DS4, "PS4 Controller"),
        pad(DECK, "Steam Deck Controller"),
    ];
    let bindings = adapter.bindings(&install).expect("bindings");
    let second = find(&bindings.found, "GCPadNew.ini", "[GCPad2] Device");
    let fix = fix_to(&adapter, &install, second, &pads, &[1]);

    let staged = adapter
        .stage_binding_fixes(&install, &[fix])
        .expect("staged");

    assert_eq!(staged.len(), 1);
    let expected = String::from_utf8(original)
        .expect("UTF-8")
        .replace(
            "[GCPad2]\nDevice = SDL/1/Steam Deck Controller",
            "[GCPad2]\nDevice = SDL/0/Steam Deck Controller",
        )
        .into_bytes();
    assert_eq!(staged[0].bytes, expected);
    assert_eq!(staged[0].path, gc);
}

#[test]
fn an_install_with_no_pad_configs_yet_has_no_bindings_and_no_unreadable_file() {
    let home = Home::from_fixture("dolphin-never-run");
    let adapter = DolphinAdapter::new("dolphin", Host::at(home.path()));
    let Some(install) = adapter.installs().into_iter().next() else {
        return;
    };

    let bindings = adapter.bindings(&install).expect("bindings");

    assert!(bindings.found.is_empty());
    assert!(bindings.unreadable.is_empty());
}

#[test]
fn a_folder_of_profiles_that_cannot_be_listed_is_unreadable_and_not_empty() {
    use std::os::unix::fs::PermissionsExt;
    let (home, adapter, install) = setup();
    let profiles = config(&home).join("Profiles/GCPad");
    fs::create_dir_all(&profiles).expect("create");
    fs::set_permissions(&profiles, fs::Permissions::from_mode(0o000)).expect("chmod");

    let bindings = adapter.bindings(&install).expect("bindings");

    fs::set_permissions(&profiles, fs::Permissions::from_mode(0o755)).expect("chmod");
    assert!(
        bindings.unreadable.iter().any(|file| file.file == profiles),
        "{:?}",
        bindings.unreadable
    );
}
