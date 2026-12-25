//! What Cemu has for Wii U downloads: its MLC folder (`mlc_path` of `settings.xml`, or Cemu's
//! default when it is empty) and its game paths. Fixture homes only.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{AdapterError, CemuAdapter, Host};
use support::homes::Home;

fn native(home: &Home) -> CemuAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    CemuAdapter::new("cemu", host)
}

fn settings(home: &Home) -> PathBuf {
    home.path().join(".config/Cemu/settings.xml")
}

#[test]
fn an_empty_mlc_path_is_cemus_default_folder_in_its_data_folder() {
    let home = Home::from_fixture("cemu-native");

    let storage = native(&home).wiiu_storage().expect("an install");

    assert_eq!(storage.mlc, home.path().join(".local/share/Cemu/mlc01"));
}

fn set_settings(home: &Home, elements: &str) {
    let text = fs::read_to_string(settings(home)).expect("read");
    let text = text
        .replace("<mlc_path></mlc_path>", "")
        .replace("<content>", &format!("<content>\n{elements}"));
    fs::write(settings(home), text).expect("write");
}

#[test]
fn a_set_mlc_path_is_the_mlc() {
    let home = Home::from_fixture("cemu-native");
    set_settings(&home, "<mlc_path>/mnt/emu/roms/wiiu/mlc01</mlc_path>");

    let storage = native(&home).wiiu_storage().expect("an install");

    assert_eq!(storage.mlc, PathBuf::from("/mnt/emu/roms/wiiu/mlc01"));
}

#[test]
fn the_game_paths_are_listed_in_the_order_settings_xml_has_them() {
    let home = Home::from_fixture("cemu-native");
    set_settings(
        &home,
        "<GamePaths><Entry>/mnt/a</Entry><Entry></Entry><Entry>/mnt/b</Entry></GamePaths>",
    );

    let storage = native(&home).wiiu_storage().expect("an install");

    assert_eq!(
        storage.game_paths,
        [PathBuf::from("/mnt/a"), PathBuf::from("/mnt/b")]
    );
}

#[test]
fn a_settings_file_that_cannot_be_read_is_an_error_and_never_the_default_folder() {
    let home = Home::from_fixture("cemu-native");
    fs::write(settings(&home), "<content><mlc_path>/mnt/x</content>").expect("write");

    let err = native(&home).wiiu_storage().expect_err("it is malformed");

    assert!(!matches!(err, AdapterError::NoInstall { .. }), "{err}");
}

#[test]
fn no_install_is_no_install() {
    let home = tempfile::tempdir().expect("temp home");

    let err = CemuAdapter::new("cemu", Host::at(home.path()))
        .wiiu_storage()
        .expect_err("nothing is installed");

    assert!(matches!(err, AdapterError::NoInstall { .. }), "{err}");
}

#[test]
fn a_flatpak_keeps_its_default_mlc_in_its_own_data_folder() {
    let home = Home::from_fixture("cemu-flatpak");

    let storage = CemuAdapter::new("cemu", Host::at(home.path()))
        .wiiu_storage()
        .expect("an install");

    assert_eq!(
        storage.mlc,
        home.path().join(".var/app/info.cemu.Cemu/data/Cemu/mlc01")
    );
}

#[test]
fn a_cemu_that_was_never_run_has_the_default_mlc_and_no_game_path() {
    let home = Home::from_fixture("cemu-never-run");

    let storage = native(&home).wiiu_storage().expect("an install");

    assert_eq!(storage.mlc, home.path().join(".local/share/Cemu/mlc01"));
    assert!(storage.game_paths.is_empty());
}
