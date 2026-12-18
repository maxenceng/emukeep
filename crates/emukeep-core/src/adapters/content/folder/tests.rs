use std::os::unix::fs::symlink;

use super::*;

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative)).unwrap()
}

/// A source with two files, and a load folder with a destination for it.
fn setup() -> (tempfile::TempDir, PlacedFolder) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "files/mod/exefs/main.pchtxt", "new");
    write(dir.path(), "files/mod/readme.txt", "hello");
    let folder = PlacedFolder {
        source: dir.path().join("files/mod"),
        destination: dir.path().join("load/ID/mod"),
        scratch: dir.path().join("load"),
    };
    (dir, folder)
}

#[test]
fn a_folder_holds_what_the_source_holds_and_nothing_else() {
    let (dir, folder) = setup();
    assert!(
        !holds(&folder.source, &folder.destination).unwrap(),
        "not there"
    );

    folder.place().unwrap().commit();
    assert!(holds(&folder.source, &folder.destination).unwrap());

    write(dir.path(), "load/ID/mod/extra.txt", "x");
    assert!(
        !holds(&folder.source, &folder.destination).unwrap(),
        "an extra file"
    );
    fs::remove_file(dir.path().join("load/ID/mod/extra.txt")).unwrap();
    write(dir.path(), "load/ID/mod/readme.txt", "changed");
    assert!(
        !holds(&folder.source, &folder.destination).unwrap(),
        "other bytes"
    );
    fs::remove_file(dir.path().join("load/ID/mod/readme.txt")).unwrap();
    assert!(
        !holds(&folder.source, &folder.destination).unwrap(),
        "a missing file"
    );
}

#[test]
fn a_symlink_does_not_hold_the_folder_whatever_it_points_at() {
    let (dir, folder) = setup();
    fs::create_dir_all(dir.path().join("load/ID")).unwrap();
    symlink(&folder.source, &folder.destination).unwrap();
    assert!(!holds(&folder.source, &folder.destination).unwrap());
}

#[test]
fn a_different_folder_is_replaced_and_what_files_does_not_hold_is_removed() {
    let (dir, folder) = setup();
    write(dir.path(), "load/ID/mod/old.txt", "old");
    write(dir.path(), "load/ID/mod/readme.txt", "old readme");
    write(dir.path(), "load/ID/other/keep.txt", "keep");

    folder.place().unwrap().commit();

    assert_eq!(read(dir.path(), "load/ID/mod/readme.txt"), "hello");
    assert_eq!(read(dir.path(), "load/ID/mod/exefs/main.pchtxt"), "new");
    assert!(!dir.path().join("load/ID/mod/old.txt").exists());
    assert_eq!(read(dir.path(), "load/ID/other/keep.txt"), "keep");
    let left: Vec<_> = fs::read_dir(dir.path().join("load")).unwrap().collect();
    assert_eq!(left.len(), 1, "no copy or old folder is left in load");
}

#[test]
fn a_symlink_at_the_destination_is_replaced_and_what_it_points_at_is_never_written() {
    let (dir, folder) = setup();
    write(dir.path(), "elsewhere/keep.txt", "mine");
    fs::create_dir_all(dir.path().join("load/ID")).unwrap();
    symlink(dir.path().join("elsewhere"), &folder.destination).unwrap();

    folder.place().unwrap().commit();

    assert!(
        !fs::symlink_metadata(&folder.destination)
            .unwrap()
            .is_symlink()
    );
    assert_eq!(read(dir.path(), "load/ID/mod/readme.txt"), "hello");
    assert_eq!(read(dir.path(), "elsewhere/keep.txt"), "mine");
    assert!(!dir.path().join("elsewhere/readme.txt").exists());
}

#[test]
fn an_undo_puts_back_the_folder_or_the_link_that_was_there() {
    let (dir, folder) = setup();
    write(dir.path(), "load/ID/mod/old.txt", "old");
    folder.place().unwrap().undo().unwrap();
    assert_eq!(read(dir.path(), "load/ID/mod/old.txt"), "old");
    assert!(!dir.path().join("load/ID/mod/readme.txt").exists());

    fs::remove_dir_all(&folder.destination).unwrap();
    write(dir.path(), "elsewhere/keep.txt", "mine");
    symlink(dir.path().join("elsewhere"), &folder.destination).unwrap();
    folder.place().unwrap().undo().unwrap();
    assert!(
        fs::symlink_metadata(&folder.destination)
            .unwrap()
            .is_symlink()
    );
    assert_eq!(read(dir.path(), "load/ID/mod/keep.txt"), "mine");
}

#[test]
fn an_undo_of_a_new_folder_removes_it() {
    let (dir, folder) = setup();
    folder.place().unwrap().undo().unwrap();
    assert!(!folder.destination.exists());
    assert!(dir.path().join("load/ID").exists());
}

#[test]
fn a_source_that_cannot_be_copied_leaves_the_old_folder_in_place() {
    let (dir, mut folder) = setup();
    write(dir.path(), "load/ID/mod/old.txt", "old");
    folder.source = dir.path().join("files/missing");

    assert!(folder.place().is_err());

    assert_eq!(read(dir.path(), "load/ID/mod/old.txt"), "old");
}
