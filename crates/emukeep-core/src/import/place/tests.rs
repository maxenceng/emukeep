use super::*;

#[test]
fn a_taken_name_gets_the_first_free_number() {
    let dir = tempfile::tempdir().expect("dir");
    assert_eq!(free_name(dir.path(), "a.nsp"), "a.nsp");
    fs::write(dir.path().join("a.nsp"), "").expect("write");
    assert_eq!(free_name(dir.path(), "a.nsp"), "a (2).nsp");
    fs::write(dir.path().join("a (2).nsp"), "").expect("write");
    assert_eq!(free_name(dir.path(), "a.nsp"), "a (3).nsp");
}

#[test]
fn a_copy_is_whole_before_it_is_in_place_and_the_source_is_gone() {
    let dir = tempfile::tempdir().expect("dir");
    let (source, destination) = (dir.path().join("s.nsp"), dir.path().join("d.nsp"));
    fs::write(&source, vec![7u8; 20 << 20]).expect("write");

    let moved = copy_then_remove(&source, &destination, &|| false);

    assert_eq!(moved, Moved::Done(None));
    assert_eq!(fs::metadata(&destination).expect("there").len(), 20 << 20);
    assert!(!source.exists());
    assert!(!partial_of(&destination).exists());
}

#[test]
fn an_interrupted_copy_leaves_nothing_in_the_destination_and_the_source_whole() {
    let dir = tempfile::tempdir().expect("dir");
    let (source, destination) = (dir.path().join("s.nsp"), dir.path().join("d.nsp"));
    fs::write(&source, vec![7u8; 20 << 20]).expect("write");
    let asked = std::cell::Cell::new(0);
    let interrupted = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };

    let moved = copy_then_remove(&source, &destination, &interrupted);

    assert_eq!(moved, Moved::Interrupted);
    assert!(!destination.exists());
    assert!(
        !partial_of(&destination).exists(),
        "the partial copy is removed"
    );
    assert_eq!(fs::metadata(&source).expect("there").len(), 20 << 20);
}

#[test]
fn a_folder_copy_is_whole_before_it_is_in_place_links_stay_links_and_the_source_is_gone() {
    let dir = tempfile::tempdir().expect("dir");
    let (source, destination) = (dir.path().join("Game"), dir.path().join("Game.ps3"));
    fs::create_dir_all(source.join("PS3_GAME/USRDIR")).expect("dirs");
    fs::write(source.join("PS3_GAME/USRDIR/EBOOT.BIN"), "SCE\0").expect("write");
    std::os::unix::fs::symlink("USRDIR/EBOOT.BIN", source.join("PS3_GAME/link")).expect("link");

    let moved = copy_folder_then_remove(&source, &destination, &|| false);

    assert_eq!(moved, Moved::Done(None));
    assert_eq!(
        fs::read(destination.join("PS3_GAME/USRDIR/EBOOT.BIN")).expect("there"),
        b"SCE\0"
    );
    assert_eq!(
        fs::read_link(destination.join("PS3_GAME/link")).expect("a link"),
        Path::new("USRDIR/EBOOT.BIN")
    );
    assert!(!source.exists());
    assert!(!partial_of(&destination).exists());
}

#[test]
fn an_interrupted_folder_copy_leaves_nothing_in_the_destination_and_the_source_whole() {
    let dir = tempfile::tempdir().expect("dir");
    let (source, destination) = (dir.path().join("Game"), dir.path().join("Game.ps3"));
    fs::create_dir_all(source.join("PS3_GAME")).expect("dirs");
    fs::write(source.join("PS3_GAME/A"), vec![1u8; 20 << 20]).expect("write");
    let asked = std::cell::Cell::new(0);
    let interrupted = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };

    let moved = copy_folder_then_remove(&source, &destination, &interrupted);

    assert_eq!(moved, Moved::Interrupted);
    assert!(!destination.exists());
    assert!(!partial_of(&destination).exists());
    assert_eq!(
        fs::metadata(source.join("PS3_GAME/A"))
            .expect("there")
            .len(),
        20 << 20
    );
}

#[test]
fn a_folder_is_renamed_into_place_on_the_same_filesystem() {
    let dir = tempfile::tempdir().expect("dir");
    let (source, destination) = (dir.path().join("Game"), dir.path().join("Game.ps3"));
    fs::create_dir_all(source.join("PS3_GAME")).expect("dirs");

    assert_eq!(
        move_folder(&source, &destination, &|| false),
        Moved::Done(None)
    );
    assert!(destination.join("PS3_GAME").is_dir());
    assert!(!source.exists());
}

#[test]
fn a_copy_that_cannot_be_written_is_removed_and_reported() {
    let dir = tempfile::tempdir().expect("dir");
    let source = dir.path().join("s.nsp");
    fs::write(&source, "bytes").expect("write");

    let moved = copy_then_remove(&source, &dir.path().join("missing/d.nsp"), &|| false);

    assert!(matches!(moved, Moved::Failed(_)), "{moved:?}");
    assert!(source.exists());
}

#[test]
fn a_copy_back_is_written_under_a_name_the_next_watch_run_clears() {
    let dir = tempfile::tempdir().expect("dir");
    let (now, was) = (dir.path().join("library"), dir.path().join("Game"));
    fs::create_dir(&now).expect("dir");
    fs::write(now.join("eboot.bin"), "x").expect("write");
    let killed = dir.path().join(".emukeep-import-Game.partial");
    fs::create_dir(&killed).expect("dir");

    assert_eq!(copy_back(&now, &was), Ok(None));

    assert!(was.join("eboot.bin").is_file());
    assert!(!killed.exists() && !now.exists());
}
