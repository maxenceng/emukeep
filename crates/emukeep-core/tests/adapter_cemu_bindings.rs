//! The pad ids Cemu's controller profiles hold, read and rewritten, from fixture homes.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, CemuAdapter, Host, StoredId};
use support::homes::Home;
use support::pads::{DS4_BLUETOOTH, DS4_USB, fix_to, pad};

fn adapter(home: &Home) -> CemuAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    CemuAdapter::new("cemu", host)
}

fn profiles(home: &Home) -> std::path::PathBuf {
    home.path().join(".config/Cemu/controllerProfiles")
}

/// Cemu's own `controller0.xml`, as a DualShock 4 left it, in place of the scrubbed one.
fn with_real_controller(home: &Home) {
    let real = support::fixtures().join("codec/machine/cemu/controller0.xml");
    fs::copy(real, profiles(home).join("controller0.xml")).expect("copy the fixture");
}

#[test]
fn the_uuid_of_an_active_controller_is_a_binding_of_the_slot_its_file_names() {
    let home = Home::from_fixture("cemu-native");
    with_real_controller(&home);
    let adapter = adapter(&home);

    let bindings = adapter.bindings(&adapter.installs()[0]).expect("bindings");

    assert!(bindings.unreadable.is_empty());
    assert_eq!(bindings.found.len(), 1);
    let found = &bindings.found[0];
    assert!(found.file.ends_with("controllerProfiles/controller0.xml"));
    assert_eq!(found.slot, Some(0));
    assert_eq!(found.written, format!("0_{DS4_BLUETOOTH}"));
    assert_eq!(found.id, StoredId::Guid(pad(DS4_BLUETOOTH, "").guid));
}

#[test]
fn a_saved_profile_has_no_slot() {
    let home = Home::from_fixture("cemu-native");
    let emudeck = support::fixtures().join("codec/emudeck/cemu/Deck-P1.xml");
    fs::copy(emudeck, profiles(&home).join("Deck-P1.xml")).expect("copy the fixture");
    let adapter = adapter(&home);

    let bindings = adapter.bindings(&adapter.installs()[0]).expect("bindings");

    let profile = bindings
        .found
        .iter()
        .find(|binding| binding.file.ends_with("Deck-P1.xml"))
        .expect("the profile's binding");
    assert_eq!(profile.slot, None);
    assert_eq!(profile.written, "0_030079f6de280000ff11000001000000");
}

#[test]
fn a_controller_of_another_api_is_not_an_sdl_binding() {
    let home = Home::from_fixture("cemu-native");
    let real = fs::read_to_string(support::fixtures().join("codec/machine/cemu/controller0.xml"))
        .expect("read the fixture");
    fs::write(
        profiles(&home).join("controller0.xml"),
        real.replace("SDLController", "Keyboard"),
    )
    .expect("write");
    let adapter = adapter(&home);

    let bindings = adapter.bindings(&adapter.installs()[0]).expect("bindings");

    assert!(bindings.found.is_empty(), "{bindings:?}");
}

#[test]
fn an_uuid_that_is_not_an_index_and_a_guid_is_listed_as_one_that_cannot_be_read() {
    let home = Home::from_fixture("cemu-native");
    let real = fs::read_to_string(support::fixtures().join("codec/machine/cemu/controller0.xml"))
        .expect("read the fixture");
    fs::write(
        profiles(&home).join("controller0.xml"),
        real.replace(DS4_BLUETOOTH, "not-a-guid"),
    )
    .expect("write");
    let adapter = adapter(&home);

    let bindings = adapter.bindings(&adapter.installs()[0]).expect("bindings");

    assert!(matches!(bindings.found[0].id, StoredId::Opaque(_)));
}

#[test]
fn a_profile_that_is_not_utf8_is_read_and_rewritten_byte_for_byte_but_its_id() {
    let home = Home::from_fixture("cemu-native");
    let real = fs::read(support::fixtures().join("codec/machine/cemu/controller0.xml"))
        .expect("read the fixture");
    // A display name in Latin-1, which Cemu writes as the pad's own name bytes.
    let latin1: Vec<u8> = String::from_utf8(real)
        .expect("UTF-8 fixture")
        .replace("PS4 Controller", "PS4 Contr\u{0}ller")
        .into_bytes()
        .into_iter()
        .map(|byte| if byte == 0 { 0xf4 } else { byte })
        .collect();
    fs::write(profiles(&home).join("controller0.xml"), &latin1).expect("write");
    let adapter = adapter(&home);
    let install = &adapter.installs()[0];
    let bindings = adapter.bindings(install).expect("bindings");
    let pads = [pad(DS4_USB, "PS4 Controller")];

    let fix = fix_to(&adapter, install, &bindings.found[0], &pads, &[0]);
    let staged = adapter
        .stage_binding_fixes(install, &[fix])
        .expect("staged");

    assert_eq!(staged.len(), 1);
    let expected: Vec<u8> = {
        let old = format!("0_{DS4_BLUETOOTH}");
        let new = format!("0_{DS4_USB}");
        let at = latin1
            .windows(old.len())
            .position(|window| window == old.as_bytes())
            .expect("the id");
        [&latin1[..at], new.as_bytes(), &latin1[at + old.len()..]].concat()
    };
    assert_eq!(staged[0].bytes, expected);
}

#[test]
fn the_index_of_an_id_counts_the_pads_before_it_that_have_the_same_guid() {
    let home = Home::from_fixture("cemu-native");
    let adapter = adapter(&home);
    let install = &adapter.installs()[0];
    let pads = [
        pad(DS4_USB, "PS4 Controller"),
        pad("030000005e0400008e02000000007200", "Xbox 360 Controller"),
        pad(DS4_USB, "PS4 Controller"),
    ];

    let id = |members: &[usize]| adapter.written_id(install, &pads, members);

    assert_eq!(id(&[0]), Some(format!("0_{DS4_USB}")));
    assert_eq!(id(&[2]), Some(format!("1_{DS4_USB}")));
    assert_eq!(id(&[0, 2]), None, "Cemu binds one pad");
    assert_eq!(id(&[]), None);
}
