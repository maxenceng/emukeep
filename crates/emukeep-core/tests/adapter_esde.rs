//! The ES-DE adapter on fixture homes: what it detects and where it places content files.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use emukeep_core::adapters::{Adapter, AdapterError, EsDeAdapter, Host, RunState};
use support::contract::FakeProcesses;
use support::homes::Home;

fn adapter(home: &Home) -> EsDeAdapter {
    EsDeAdapter::new("esde", Host::at(home.path()))
}

/// A `files/` dir holding `name` with `text`.
fn files(name: &str, text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a content file");
    dir
}

fn custom_systems(home: &Home) -> std::path::PathBuf {
    home.path().join("ES-DE/custom_systems")
}

#[test]
fn es_de_is_found_by_its_folder() {
    let home = Home::from_fixture("esde");

    let installs = adapter(&home).installs();

    assert_eq!(installs.len(), 1);
    assert!(installs[0].files.is_empty(), "it has no file to edit");
    assert!(
        adapter(&Home::from_fixture("emudeck"))
            .installs()
            .is_empty(),
        "a home with no ES-DE folder has no install"
    );
}

#[test]
fn a_file_is_placed_in_custom_systems_and_the_folder_is_made() {
    let home = Home::from_fixture("esde");
    let source = files("es_systems.xml", "<systemList/>\n");
    let adapter = adapter(&home);

    let placed = adapter
        .place_content(source.path(), Path::new("es_systems.xml"))
        .expect("placed");

    assert_eq!(placed, custom_systems(&home).join("es_systems.xml"));
    assert_eq!(
        fs::read_to_string(&placed).expect("read the copy"),
        "<systemList/>\n"
    );
}

#[test]
fn a_file_in_a_folder_of_files_keeps_its_path_and_a_placed_file_is_replaced() {
    let home = Home::from_fixture("esde");
    let adapter = adapter(&home);
    let first = files("sub/es_find_rules.xml", "old");
    let second = files("sub/es_find_rules.xml", "new");

    adapter
        .place_content(first.path(), Path::new("./sub/es_find_rules.xml"))
        .expect("placed");
    let placed = adapter
        .place_content(second.path(), Path::new("sub/es_find_rules.xml"))
        .expect("replaced");

    assert_eq!(placed, custom_systems(&home).join("sub/es_find_rules.xml"));
    assert_eq!(fs::read_to_string(placed).expect("read the copy"), "new");
}

#[test]
fn what_is_not_a_file_inside_files_is_refused_before_anything_is_written() {
    let home = Home::from_fixture("esde");
    let source = files("es_systems.xml", "x");
    fs::create_dir(source.path().join("dir")).expect("a directory");
    let adapter = adapter(&home);

    for relative in ["../es_systems.xml", "/etc/passwd", "dir", "missing.xml", ""] {
        let err = adapter
            .content_destination(source.path(), Path::new(relative))
            .expect_err(relative);

        assert!(
            matches!(err, AdapterError::Io { .. }),
            "{relative}: {err:?}"
        );
    }
    assert!(!custom_systems(&home).exists());
}

#[test]
fn a_destination_that_is_a_symlink_is_replaced_and_its_target_is_left_alone() {
    let home = Home::from_fixture("esde");
    let elsewhere = home.path().join("dotfiles/es_systems.xml");
    fs::create_dir_all(elsewhere.parent().expect("a parent")).expect("create dirs");
    fs::write(&elsewhere, "the old setup's file").expect("write the target");
    let destination = custom_systems(&home).join("es_systems.xml");
    fs::create_dir_all(destination.parent().expect("a parent")).expect("create dirs");
    symlink(&elsewhere, &destination).expect("link the destination");
    let source = files("es_systems.xml", "<systemList/>\n");

    adapter(&home)
        .place_content(source.path(), Path::new("es_systems.xml"))
        .expect("placed");

    let meta = fs::symlink_metadata(&destination).expect("stat the destination");
    assert!(
        meta.file_type().is_file(),
        "the link is gone, the file is there"
    );
    assert_eq!(
        fs::read_to_string(&destination).expect("read the copy"),
        "<systemList/>\n"
    );
    assert_eq!(
        fs::read_to_string(&elsewhere).expect("read the target"),
        "the old setup's file",
        "nothing is written through the link"
    );
}

#[test]
fn a_symlink_to_nowhere_is_replaced_too() {
    let home = Home::from_fixture("esde");
    let destination = custom_systems(&home).join("es_systems.xml");
    fs::create_dir_all(destination.parent().expect("a parent")).expect("create dirs");
    symlink(home.path().join("gone/es_systems.xml"), &destination).expect("link");
    let source = files("es_systems.xml", "x");

    adapter(&home)
        .place_content(source.path(), Path::new("es_systems.xml"))
        .expect("placed");

    assert_eq!(
        fs::read_to_string(&destination).expect("read the copy"),
        "x"
    );
    assert!(
        !home.path().join("gone").exists(),
        "nothing is made at the target"
    );
}

#[test]
fn es_de_running_is_told_by_its_process() {
    let home = Home::from_fixture("esde");
    let adapter = adapter(&home);

    for name in ["es-de", "ES-DE", "ES-DE.AppImage"] {
        let running = FakeProcesses {
            names: vec!["bash", name],
            flatpak: vec![],
        };
        assert_eq!(adapter.is_running(&running), RunState::Running, "{name}");
    }
    let idle = FakeProcesses {
        names: vec!["bash", "emudeck"],
        flatpak: vec![],
    };
    assert_eq!(adapter.is_running(&idle), RunState::NotRunning);
}
