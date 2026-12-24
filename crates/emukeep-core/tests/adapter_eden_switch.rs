//! What Eden has for Switch downloads: the external content folders its `qt-config.ini` lists
//! (updates and DLC go in the first), where its keys are, and whether the installed build reads
//! compressed files as they are. Fixture homes only.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{AdapterError, EdenAdapter, Host};
use support::homes::Home;

fn native(home: &Home) -> EdenAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    EdenAdapter::new("eden", host)
}

fn config(home: &Home) -> PathBuf {
    home.path().join(".config/eden/qt-config.ini")
}

fn list_content_folders(home: &Home, lines: &str) {
    let text = fs::read_to_string(config(home)).expect("read");
    let text = text.replace(
        "Paths\\gamedirs\\size=0\n",
        &format!("Paths\\gamedirs\\size=0\n{lines}"),
    );
    fs::write(config(home), text).expect("write");
}

#[test]
fn eden_lists_its_external_content_folders_in_the_order_its_config_numbers_them() {
    let home = Home::from_fixture("eden-native");
    list_content_folders(
        &home,
        "Paths\\external_content_dirs\\1\\path=/mnt/a\nPaths\\external_content_dirs\\2\\path=/mnt/b\nPaths\\external_content_dirs\\size=2\n",
    );

    let content = native(&home).switch_content().expect("an install");

    assert_eq!(
        content.content_folders,
        [PathBuf::from("/mnt/a"), PathBuf::from("/mnt/b")]
    );
}

#[test]
fn an_eden_with_no_external_content_folder_lists_none() {
    let home = Home::from_fixture("eden-native");

    let content = native(&home).switch_content().expect("an install");

    assert!(content.content_folders.is_empty());
}

#[test]
fn a_listed_folder_with_no_path_or_an_empty_one_is_not_a_folder() {
    let home = Home::from_fixture("eden-native");
    list_content_folders(
        &home,
        "Paths\\external_content_dirs\\1\\path=\nPaths\\external_content_dirs\\3\\path=/mnt/c\nPaths\\external_content_dirs\\size=3\n",
    );

    let content = native(&home).switch_content().expect("an install");

    assert_eq!(content.content_folders, [PathBuf::from("/mnt/c")]);
}

#[test]
fn the_keys_are_in_the_keys_folder_of_edens_data_folder() {
    let home = Home::from_fixture("eden-native");

    let content = native(&home).switch_content().expect("an install");

    assert_eq!(content.keys, home.path().join(".local/share/eden/keys"));
}

#[test]
fn eden_reads_compressed_files_as_they_are_from_0_2_2_rc0_and_not_at_0_2_1() {
    let home = Home::from_fixture("eden-native");
    let metainfo = home
        .path()
        .join("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml");
    let reads = |release: &str| {
        let text = fs::read_to_string(&metainfo)
            .expect("read")
            .replace("v0.2.1", release);
        fs::write(&metainfo, text).expect("write");
        let content = native(&home).switch_content().expect("an install");
        let reads = content.reads_compressed;
        fs::write(
            &metainfo,
            fs::read_to_string(&metainfo)
                .expect("read")
                .replace(release, "v0.2.1"),
        )
        .expect("restore");
        reads
    };

    assert!(!reads("v0.2.1"));
    assert!(reads("v0.2.2-rc0"));
    assert!(reads("v0.2.2"));
}

#[test]
fn an_eden_whose_version_cannot_be_read_does_not_read_them() {
    let home = Home::from_fixture("eden-native");
    fs::remove_file(
        home.path()
            .join("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml"),
    )
    .expect("remove");

    let content = native(&home).switch_content().expect("an install");

    assert!(!content.reads_compressed);
}

#[test]
fn a_home_with_no_eden_has_no_switch_content_to_ask_about() {
    let dir = tempfile::tempdir().expect("home");

    let err = EdenAdapter::new("eden", Host::at(dir.path()))
        .switch_content()
        .expect_err("no install");

    assert!(matches!(err, AdapterError::NoInstall { .. }), "{err:?}");
}
