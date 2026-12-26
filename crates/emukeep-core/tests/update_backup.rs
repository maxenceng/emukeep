//! Config backups: each run copies an emulator's files before its promotion, putting one back
//! restores every byte (and removes a file that was not there), only the last runs are kept, and
//! the backup taken while an emulator had a given version can be found again.

use std::fs;

use emukeep_core::update::{Backup, Store};

#[test]
fn a_backup_puts_every_file_back_as_it_was() {
    let home = tempfile::tempdir().expect("home");
    let config = home.path().join("config");
    fs::create_dir_all(config.join("games")).expect("config");
    let settings = config.join("settings.ini");
    fs::write(&settings, b"[General]\nkey = 1\r\n").expect("settings");
    let game = config.join("games").join("0100.ini");
    let store = Store::at(&home.path().join("state"));

    let backup = Backup::take(
        &store,
        "20261224T100000Z",
        "pcsx2",
        "2.4.0",
        &[settings.clone(), game.clone()],
        &[],
    )
    .expect("backed up");
    fs::write(&settings, b"changed").expect("change");
    fs::write(&game, b"made after the backup").expect("new");

    backup.restore().expect("restored");

    assert_eq!(
        fs::read(&settings).expect("read"),
        b"[General]\nkey = 1\r\n"
    );
    assert!(!game.exists(), "a file that was not there is removed");
    assert_eq!(backup.version(), "2.4.0");
}

#[test]
fn a_config_the_user_linked_elsewhere_keeps_its_link() {
    let home = tempfile::tempdir().expect("home");
    let dotfiles = home.path().join("dotfiles");
    fs::create_dir_all(&dotfiles).expect("dotfiles");
    let real = dotfiles.join("settings.ini");
    fs::write(&real, b"mine").expect("real");
    let config = home.path().join("config");
    fs::create_dir_all(&config).expect("config");
    let settings = config.join("settings.ini");
    std::os::unix::fs::symlink(&real, &settings).expect("link");
    let store = Store::at(&home.path().join("state"));
    let backup = Backup::take(
        &store,
        "20261224T100000Z",
        "pcsx2",
        "2.4.0",
        std::slice::from_ref(&settings),
        &[],
    )
    .expect("backed up");
    fs::write(&settings, b"applied").expect("change through the link");

    backup.restore().expect("restored");

    assert!(
        fs::symlink_metadata(&settings)
            .expect("there")
            .file_type()
            .is_symlink(),
        "the link is still a link"
    );
    assert_eq!(fs::read(&real).expect("read"), b"mine");
}

#[test]
fn only_the_last_runs_are_kept() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("settings.ini");
    fs::write(&file, b"x").expect("file");
    let store = Store::at(&home.path().join("state"));
    for day in 10..20 {
        let run = format!("202612{day}T100000Z");
        Backup::take(
            &store,
            &run,
            "cemu",
            "2.6",
            std::slice::from_ref(&file),
            &[],
        )
        .expect("taken");
    }

    Backup::prune(&store, 8).expect("pruned");

    let mut runs: Vec<String> = fs::read_dir(store.root().join("backups"))
        .expect("backups")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    runs.sort();
    assert_eq!(runs.len(), 8);
    assert_eq!(runs[0], "20261212T100000Z");
}

#[test]
fn the_newest_backup_taken_from_a_version_is_found() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("Config.json");
    let store = Store::at(&home.path().join("state"));
    fs::write(&file, b"from 1.3.1, first").expect("file");
    Backup::take(
        &store,
        "20261201T100000Z",
        "ryubing",
        "1.3.1",
        std::slice::from_ref(&file),
        &[],
    )
    .expect("taken");
    fs::write(&file, b"from 1.3.1, later").expect("file");
    Backup::take(
        &store,
        "20261208T100000Z",
        "ryubing",
        "1.3.1",
        std::slice::from_ref(&file),
        &[],
    )
    .expect("taken");
    fs::write(&file, b"from 1.3.2").expect("file");
    Backup::take(
        &store,
        "20261215T100000Z",
        "ryubing",
        "1.3.2",
        std::slice::from_ref(&file),
        &[],
    )
    .expect("taken");

    let found = Backup::from_version(&store, "ryubing", "1.3.1").expect("found");
    found.restore().expect("restored");

    assert_eq!(fs::read(&file).expect("read"), b"from 1.3.1, later");
    assert!(Backup::from_version(&store, "ryubing", "1.2.0").is_none());
    assert!(Backup::from_version(&store, "cemu", "1.3.1").is_none());
}

#[test]
fn a_backup_copied_into_the_rollback_store_outlives_the_pruning() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("settings.ini");
    fs::write(&file, b"before the update").expect("file");
    let store = Store::at(&home.path().join("state"));
    let backup = Backup::take(
        &store,
        "20261224T100000Z",
        "cemu",
        "2.6",
        std::slice::from_ref(&file),
        &[],
    )
    .expect("taken");

    let kept = backup.keep_in(&store.rollback("cemu")).expect("kept");
    Backup::prune(&store, 0).expect("pruned");
    fs::write(&file, b"after").expect("file");
    kept.restore().expect("restored");

    assert_eq!(fs::read(&file).expect("read"), b"before the update");
    let again = Backup::at(&store.rollback("cemu").join("config")).expect("readable");
    assert_eq!(again.version(), "2.6");
}

#[test]
fn a_folder_placed_whole_is_put_back_whole_and_one_that_was_not_there_is_removed() {
    let home = tempfile::tempdir().expect("home");
    let packs = home.path().join("graphicPacks");
    let own = packs.join("Own");
    fs::create_dir_all(own.join("shaders")).expect("pack");
    fs::write(own.join("rules.txt"), b"mine").expect("rules");
    fs::write(own.join("shaders/a.txt"), b"shader").expect("shader");
    let fresh = packs.join("Fresh");
    let store = Store::at(&home.path().join("state"));
    let backup = Backup::take(
        &store,
        "20261224T100000Z",
        "cemu",
        "2.6",
        &[],
        &[own.clone(), fresh.clone()],
    )
    .expect("backed up");
    fs::remove_dir_all(&own).expect("replaced");
    fs::create_dir_all(&own).expect("replaced");
    fs::write(own.join("rules.txt"), b"placed").expect("placed");
    fs::create_dir_all(&fresh).expect("placed");

    let again = Backup::at(&store.backups().join("20261224T100000Z/cemu")).expect("readable");
    again.restore().expect("restored");

    assert_eq!(fs::read(own.join("rules.txt")).expect("read"), b"mine");
    assert_eq!(
        fs::read(own.join("shaders/a.txt")).expect("read"),
        b"shader"
    );
    assert!(!fresh.exists(), "a folder that was not there is removed");
    assert!(
        fs::read_dir(&packs).expect("packs").all(|entry| !entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .starts_with('.')),
        "nothing is left beside the packs"
    );
    drop(backup);
}

#[test]
fn a_link_a_placement_replaced_is_made_again_and_its_target_is_untouched() {
    let home = tempfile::tempdir().expect("home");
    let shared = home.path().join("shared.yml");
    fs::write(&shared, b"shared").expect("shared");
    let patches = home.path().join("patches");
    fs::create_dir_all(&patches).expect("patches");
    let placed = patches.join("p.yml");
    std::os::unix::fs::symlink(&shared, &placed).expect("link");
    let store = Store::at(&home.path().join("state"));
    let backup = Backup::take(
        &store,
        "20261224T100000Z",
        "rpcs3",
        "0.0.34",
        std::slice::from_ref(&placed),
        &[],
    )
    .expect("backed up");
    fs::remove_file(&placed).expect("replaced");
    fs::write(&placed, b"placed").expect("placed");

    let again = Backup::at(&store.backups().join("20261224T100000Z/rpcs3")).expect("readable");
    again.restore().expect("restored");

    assert_eq!(fs::read_link(&placed).expect("a link again"), shared);
    assert_eq!(fs::read(&shared).expect("read"), b"shared");
    drop(backup);
}

#[test]
fn the_folder_of_prune_backups_is_no_run_and_is_never_pruned_or_counted() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("settings.ini");
    fs::write(&file, b"x").expect("file");
    let store = Store::at(&home.path().join("state"));
    Backup::take(
        &store,
        "prune/20261201T100000Z",
        "dolphin",
        "2609",
        std::slice::from_ref(&file),
        &[],
    )
    .expect("taken");
    for day in 10..12 {
        let run = format!("202612{day}T100000Z");
        Backup::take(
            &store,
            &run,
            "cemu",
            "2.6",
            std::slice::from_ref(&file),
            &[],
        )
        .expect("taken");
    }

    Backup::prune(&store, 2).expect("pruned");

    let prune = store.backups().join("prune/20261201T100000Z/dolphin");
    assert!(
        prune.join("manifest.toml").is_file(),
        "prune's backup stays"
    );
    assert!(store.backups().join("20261210T100000Z").is_dir());
    assert!(
        Backup::from_version(&store, "dolphin", "2609").is_none(),
        "it is no run to roll back to"
    );
}

#[test]
fn a_prune_run_names_the_folder_its_backup_fills_and_two_in_one_second_do_not_share_one() {
    let home = tempfile::tempdir().expect("home");
    let file = home.path().join("settings.ini");
    fs::write(&file, b"x").expect("file");
    let store = Store::at(&home.path().join("state"));
    let now = 1_798_365_600;

    let first = store.prune_run(now);
    Backup::take(
        &store,
        &first.run,
        "dolphin",
        "2609",
        std::slice::from_ref(&file),
        &[],
    )
    .expect("taken");
    assert!(first.folder.join("dolphin/manifest.toml").is_file());

    let second = store.prune_run(now);
    assert_ne!(second.folder, first.folder);
    assert_eq!(second.folder.parent(), first.folder.parent());
}
