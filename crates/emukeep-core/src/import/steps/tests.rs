use super::*;

fn never() -> bool {
    false
}

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

#[test]
fn every_step_is_done_in_order() {
    let root = dir();
    let (a, b) = (root.path().join("a.chd"), root.path().join("f/a.chd"));
    fs::write(&a, "disc").unwrap();
    let list = root.path().join("f/f.m3u");
    let steps = [
        Step::MakeDir(root.path().join("f")),
        Step::Move {
            from: a.clone(),
            to: b.clone(),
        },
        Step::Create {
            path: list.clone(),
            bytes: b"a.chd\n".to_vec(),
        },
    ];

    run(&steps, &never).unwrap();

    assert_eq!(fs::read_to_string(&b).unwrap(), "disc");
    assert_eq!(fs::read_to_string(&list).unwrap(), "a.chd\n");
    assert!(!a.exists());
}

#[test]
fn a_failure_partway_puts_every_earlier_step_back() {
    let root = dir();
    let (a, c) = (root.path().join("a.chd"), root.path().join("c.chd"));
    fs::write(&a, "A").unwrap();
    fs::write(&c, "C").unwrap();
    let list = root.path().join("list.txt");
    fs::write(&list, "old").unwrap();
    let steps = [
        Step::MakeDir(root.path().join("f")),
        Step::Move {
            from: a.clone(),
            to: root.path().join("f/a.chd"),
        },
        Step::Replace {
            path: list.clone(),
            bytes: b"new".to_vec(),
            original: b"old".to_vec(),
        },
        Step::Delete {
            path: c.clone(),
            original: b"C".to_vec(),
        },
        // Nothing to move: the failure.
        Step::Move {
            from: root.path().join("missing.chd"),
            to: root.path().join("f/missing.chd"),
        },
    ];

    let stopped = run(&steps, &never).unwrap_err();

    assert!(stopped.why.contains("missing.chd"), "{}", stopped.why);
    assert_eq!(stopped.not_restored, Vec::<String>::new());
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(fs::read_to_string(&c).unwrap(), "C");
    assert_eq!(fs::read_to_string(&list).unwrap(), "old");
    assert!(!root.path().join("f").exists());
}

#[test]
fn a_move_never_replaces_what_is_there() {
    let root = dir();
    let (a, b) = (root.path().join("a"), root.path().join("b"));
    fs::write(&a, "A").unwrap();
    fs::write(&b, "B").unwrap();

    let stopped = run(
        &[Step::Move {
            from: a.clone(),
            to: b.clone(),
        }],
        &never,
    )
    .unwrap_err();

    assert!(stopped.why.contains("already there"), "{}", stopped.why);
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
}

#[test]
fn a_file_that_changed_since_it_was_read_is_not_replaced() {
    let root = dir();
    let list = root.path().join("gamelist.xml");
    fs::write(&list, "changed by someone").unwrap();

    let stopped = run(
        &[Step::Replace {
            path: list.clone(),
            bytes: b"new".to_vec(),
            original: b"old".to_vec(),
        }],
        &never,
    )
    .unwrap_err();

    assert!(stopped.why.contains("changed since it was read"));
    assert_eq!(fs::read_to_string(&list).unwrap(), "changed by someone");
}

#[test]
fn an_interruption_between_steps_puts_the_steps_done_back() {
    let root = dir();
    let (a, b) = (root.path().join("a"), root.path().join("b"));
    fs::write(&a, "A").unwrap();
    let calls = std::cell::Cell::new(0);
    let interrupted = || {
        calls.set(calls.get() + 1);
        calls.get() > 1
    };
    let steps = [
        Step::Move {
            from: a.clone(),
            to: b.clone(),
        },
        Step::Create {
            path: root.path().join("c"),
            bytes: Vec::new(),
        },
    ];

    let stopped = run(&steps, &interrupted).unwrap_err();

    assert_eq!(stopped.why, "interrupted");
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert!(!b.exists());
    assert!(!root.path().join("c").exists());
}

#[test]
fn a_backup_is_copied_with_its_folders_and_removed_when_the_run_is_undone() {
    let root = dir();
    let save = root.path().join("Game (Disc 1).srm");
    fs::write(&save, "save").unwrap();
    let kept = root.path().join("backup/psx/Game (Disc 1).srm");
    let steps = [
        Step::Backup {
            from: save.clone(),
            to: kept.clone(),
        },
        Step::Move {
            from: root.path().join("nope"),
            to: root.path().join("x"),
        },
    ];

    run(&steps, &never).unwrap_err();

    assert!(
        !kept.exists(),
        "a backup of a run that was undone is not kept"
    );
    assert_eq!(fs::read_to_string(&save).unwrap(), "save");
    run(&steps[..1], &never).unwrap();
    assert_eq!(fs::read_to_string(&kept).unwrap(), "save");
}

#[test]
fn a_deleted_file_comes_back_and_so_does_an_emptied_folder() {
    let root = dir();
    let folder = root.path().join("Game.m3u");
    fs::create_dir(&folder).unwrap();
    let list = folder.join("Game.m3u");
    fs::write(&list, "a\nb\n").unwrap();
    let steps = [
        Step::Delete {
            path: list.clone(),
            original: b"a\nb\n".to_vec(),
        },
        Step::RemoveDir(folder.clone()),
        Step::Move {
            from: root.path().join("nope"),
            to: root.path().join("x"),
        },
    ];

    run(&steps, &never).unwrap_err();

    assert_eq!(fs::read_to_string(&list).unwrap(), "a\nb\n");
}
