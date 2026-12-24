//! Promoting a program build: the candidate takes the install's own path in one rename, the build
//! it replaces is kept in the rollback store, and putting that one back is the same rename.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;

use emukeep_core::update::{Store, promote_program, restore_program};

#[test]
fn a_program_build_is_replaced_at_its_own_path_and_the_old_one_is_kept() {
    let home = tempfile::tempdir().expect("home");
    let apps = home.path().join("Applications");
    fs::create_dir_all(&apps).expect("apps");
    let installed = apps.join("Cemu.AppImage");
    fs::write(&installed, b"old build").expect("installed");
    let cache = home.path().join("cache");
    fs::create_dir_all(&cache).expect("cache");
    let candidate = cache.join("Cemu-2.7-x86_64.AppImage");
    fs::write(&candidate, b"new build").expect("candidate");
    let store = Store::at(&home.path().join("state"));

    promote_program(&installed, &candidate, &store.rollback("cemu")).expect("promoted");

    assert_eq!(fs::read(&installed).expect("read"), b"new build");
    let mode = fs::metadata(&installed).expect("meta").permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "the promoted build runs");
    assert_eq!(
        fs::read(store.rollback("cemu").join("build")).expect("kept"),
        b"old build"
    );
    assert!(candidate.is_file(), "the candidate stays in the cache");
    let leftovers: Vec<_> = fs::read_dir(&apps)
        .expect("list")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(leftovers, ["Cemu.AppImage"], "no temporary file is left");
}

#[test]
fn the_kept_build_goes_back_to_the_install_path() {
    let home = tempfile::tempdir().expect("home");
    let installed = home.path().join("Cemu.AppImage");
    fs::write(&installed, b"old build").expect("installed");
    let candidate = home.path().join("candidate.AppImage");
    fs::write(&candidate, b"new build").expect("candidate");
    let store = Store::at(&home.path().join("state"));
    promote_program(&installed, &candidate, &store.rollback("cemu")).expect("promoted");

    restore_program(&installed, &store.rollback("cemu")).expect("restored");

    assert_eq!(fs::read(&installed).expect("read"), b"old build");
}

#[test]
fn a_symlinked_install_is_refused_and_left_alone() {
    let home = tempfile::tempdir().expect("home");
    let real = home.path().join("real.AppImage");
    fs::write(&real, b"old build").expect("real");
    let installed = home.path().join("Cemu.AppImage");
    std::os::unix::fs::symlink(&real, &installed).expect("link");
    let candidate = home.path().join("candidate.AppImage");
    fs::write(&candidate, b"new build").expect("candidate");
    let store = Store::at(&home.path().join("state"));

    let why = promote_program(&installed, &candidate, &store.rollback("cemu"))
        .expect_err("a link is not replaced");

    assert!(why.contains("link"), "{why}");
    assert!(fs::symlink_metadata(&installed).expect("meta").is_symlink());
    assert_eq!(fs::read(&real).expect("read"), b"old build");
}
