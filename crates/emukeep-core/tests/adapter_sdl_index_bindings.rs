//! The pad positions PCSX2's and DuckStation's configs hold (`SDL-<index>/<button>`), read with the
//! configs the emulators wrote (the codec fixtures) in the fixture homes of their Flatpaks. They
//! are listed to be checked, and nothing can be rewritten.

mod support;

use std::fs;

use emukeep_core::adapters::{
    Adapter, DuckstationAdapter, Host, Install, Pcsx2Adapter, StoredBinding, StoredId,
};
use support::homes::Home;

fn pcsx2() -> (Home, Pcsx2Adapter, Install) {
    let home = Home::from_fixture("pcsx2-flatpak");
    let adapter = Pcsx2Adapter::new("pcsx2", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    let real = support::fixtures().join("codec/machine/pcsx2/PCSX2.ini");
    fs::copy(real, &install.files["PCSX2.ini"]).expect("copy the real config");
    (home, adapter, install)
}

fn duckstation() -> (Home, DuckstationAdapter, Install) {
    let home = Home::from_fixture("duckstation-flatpak");
    let adapter = DuckstationAdapter::new("duckstation", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    let real = support::fixtures().join("codec/machine/duckstation/settings.ini");
    fs::copy(real, &install.files["settings.ini"]).expect("copy the real config");
    (home, adapter, install)
}

/// The bindings of the active config at `place`.
fn by_place<'a>(found: &'a [StoredBinding], place: &str) -> Vec<&'a StoredBinding> {
    found
        .iter()
        .filter(|binding| binding.place == place && binding.slot.is_some())
        .collect()
}

#[test]
fn pcsx2_names_the_pad_of_a_player_by_its_position_in_the_players_section() {
    let (_home, adapter, install) = pcsx2();

    let found = adapter.bindings(&install).expect("bindings").found;

    let first = by_place(&found, "[Pad1]");
    assert_eq!(first.len(), 1, "{found:#?}");
    assert_eq!(first[0].slot, Some(0));
    assert_eq!(first[0].id, StoredId::Index(0));
    assert!(first[0].uses > 10, "{}", first[0].uses);
    // Pad 3 to 8 are empty in the real file.
    assert!(by_place(&found, "[Pad3]").is_empty());
}

#[test]
fn the_hotkeys_are_not_a_players_pad() {
    let (_home, adapter, install) = pcsx2();

    let found = adapter.bindings(&install).expect("bindings").found;

    assert!(
        found
            .iter()
            .all(|binding| binding.place.starts_with("[Pad"))
    );
}

#[test]
fn a_combo_names_the_position_of_each_of_its_buttons_and_another_player_has_its_own() {
    let (_home, adapter, install) = pcsx2();
    let text = fs::read_to_string(&install.files["PCSX2.ini"]).expect("read");
    fs::write(
        &install.files["PCSX2.ini"],
        text.replacen(
            "[Pad2]\n",
            "[Pad2]\nLeft = SDL-1/DPadLeft & SDL-2/Back\n",
            1,
        ),
    )
    .expect("write");

    let found = adapter.bindings(&install).expect("bindings").found;

    let second: Vec<_> = by_place(&found, "[Pad2]")
        .into_iter()
        .map(|binding| (binding.slot, binding.id.clone()))
        .collect();
    assert!(
        second.contains(&(Some(1), StoredId::Index(1))),
        "{second:?}"
    );
    assert!(
        second.contains(&(Some(1), StoredId::Index(2))),
        "{second:?}"
    );
}

#[test]
fn duckstation_names_the_pad_of_a_player_the_same_way() {
    let (_home, adapter, install) = duckstation();

    let found = adapter.bindings(&install).expect("bindings").found;

    let first = by_place(&found, "[Pad1]");
    assert_eq!(first.len(), 1, "{found:#?}");
    assert_eq!(first[0].slot, Some(0));
    assert_eq!(first[0].id, StoredId::Index(0));
}

#[test]
fn a_position_is_never_rewritten_and_no_id_is_written_for_it() {
    let (_home, adapter, install) = pcsx2();
    let found = adapter.bindings(&install).expect("bindings").found;

    assert_eq!(adapter.written_id(&install, &[], &[0]), None);
    assert!(
        adapter
            .stage_binding_fixes(
                &install,
                &[emukeep_core::adapters::BindingFix {
                    binding: found[0].clone(),
                    new: "SDL-1".to_owned()
                }]
            )
            .is_err()
    );
}

#[test]
fn a_saved_input_profile_is_listed_with_no_slot() {
    let (_home, adapter, install) = pcsx2();
    let profiles = install.files["PCSX2.ini"]
        .parent()
        .and_then(std::path::Path::parent)
        .expect("a data root")
        .join("inputprofiles");
    fs::create_dir_all(&profiles).expect("create");
    fs::write(
        profiles.join("Mine.ini"),
        "[Pad1]\nCross = SDL-1/FaceSouth\n",
    )
    .expect("write");
    let install = adapter.installs().remove(0);

    let found = adapter.bindings(&install).expect("bindings").found;

    let profile = found
        .iter()
        .find(|binding| binding.file.ends_with("Mine.ini"))
        .expect("the profile's");
    assert_eq!(
        (profile.slot, profile.id.clone()),
        (None, StoredId::Index(1))
    );
}
