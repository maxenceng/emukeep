//! The import pass over loose items of a watch folder, with a fake importer: what becomes of an
//! item the importer imports, finds already in the library, does not recognise or fails, and what
//! the pass leaves alone.

mod support;

use std::fs;
use std::time::Duration;

use support::pass::Rig;

#[test]
fn an_imported_item_goes_to_the_trash_and_is_reported_and_logged() {
    let rig = Rig::new();
    rig.put("switch", "Game_One [0100AAAA00000000].ok", "bytes");

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert_eq!(
        go.seen.borrow()[0].0,
        "Game_One [0100AAAA00000000].ok",
        "the importer is given the item as it is"
    );
    assert_eq!(
        go.seen.borrow()[0].1,
        "Game One [0100AAAA00000000]",
        "and its title, cleaned"
    );
    assert_eq!(report.done, ["imported Game_One [0100AAAA00000000].ok"]);
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(rig.names("Downloads/switch").is_empty(), "consumed");
    assert_eq!(rig.trashed(), ["Game_One [0100AAAA00000000].ok"]);
    assert_eq!(
        rig.log(),
        "2026-12-24T10:00:00Z ok    imported Game_One [0100AAAA00000000].ok\n"
    );
}

#[test]
fn an_item_already_in_the_library_is_skipped_and_its_source_goes_to_the_trash() {
    let rig = Rig::new();
    rig.put("switch", "Game.dup", "bytes");

    let report = rig.go().importing(&["switch"]).run();

    assert!(report.done.is_empty(), "{report:?}");
    assert_eq!(report.skipped, ["Game.dup (already in library)"]);
    assert_eq!(rig.trashed(), ["Game.dup"]);
    assert!(rig.names("Downloads/switch").is_empty());
    assert!(
        rig.log().contains("skip  Game.dup (already in library)"),
        "{}",
        rig.log()
    );
}

#[test]
fn an_item_the_importer_does_not_recognise_goes_to_the_failed_folder_with_the_reason() {
    let rig = Rig::new();
    rig.put("switch", "notes.txt", "hello");

    let report = rig.go().importing(&["switch"]).run();

    assert_eq!(rig.failed("switch"), ["notes.txt"]);
    assert!(rig.names("Downloads/switch").is_empty());
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].name, "notes.txt");
    assert_eq!(
        report.failed[0].reason,
        "not a recognised switch file or folder"
    );
    assert!(
        rig.log()
            .contains("fail  notes.txt: not a recognised switch file or folder"),
        "{}",
        rig.log()
    );
    assert!(
        rig.trashed().is_empty(),
        "nothing is trashed that was not consumed"
    );
}

#[test]
fn an_item_the_importer_fails_goes_to_the_failed_folder_with_its_reason() {
    let rig = Rig::new();
    rig.put("ps3", "Game.bad", "bytes");

    let report = rig.go().importing(&["ps3"]).run();

    assert_eq!(rig.failed("ps3"), ["Game.bad"]);
    assert_eq!(report.failed[0].reason, "Game.bad is broken");
}

#[test]
fn a_failed_name_that_is_taken_gets_a_number() {
    let rig = Rig::new();
    let failed = rig.path("Downloads/emu-import-failed/switch");
    fs::create_dir_all(&failed).expect("failed folder");
    fs::write(failed.join("Game.bad"), "an earlier failure").expect("earlier");
    fs::write(failed.join("Game (2).bad"), "an earlier failure").expect("earlier");
    rig.put("switch", "Game.bad", "bytes");

    rig.go().importing(&["switch"]).run();

    assert_eq!(
        rig.failed("switch"),
        ["Game (2).bad", "Game (3).bad", "Game.bad"]
    );
    assert_eq!(
        fs::read_to_string(failed.join("Game.bad")).expect("kept"),
        "an earlier failure"
    );
}

#[test]
fn a_folder_is_one_item_and_what_the_importer_leaves_of_it_goes_to_the_trash() {
    let rig = Rig::new();
    let folder = rig.watch("switch").join("Some Game");
    fs::create_dir_all(&folder).expect("folder");
    fs::write(folder.join("game.ok"), "x").expect("file");
    fs::write(folder.join("readme.nfo"), "x").expect("file");
    for path in [
        folder.join("game.ok"),
        folder.join("readme.nfo"),
        folder.clone(),
    ] {
        support::pass::changed_at(&path, support::pass::start() - Duration::from_secs(3600));
    }

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert_eq!(go.seen.borrow().len(), 1, "one call for the folder");
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(rig.trashed(), ["Some Game"]);
    assert!(rig.names("Downloads/switch").is_empty());
}

#[test]
fn hidden_entries_are_ignored() {
    let rig = Rig::new();
    rig.put("switch", ".hidden.ok", "x");

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert!(go.seen.borrow().is_empty());
    assert_eq!(rig.names("Downloads/switch"), [".hidden.ok"]);
    assert!(
        report.done.is_empty() && report.failed.is_empty(),
        "{report:?}"
    );
}

#[test]
fn a_watch_folder_whose_system_has_no_importer_is_left_completely_untouched() {
    let rig = Rig::new();
    let kept = rig.put("ps4", "Game.ok", "bytes");
    let archive = rig.put("ps4", "Pack.zip", "zip");
    let stamp = fs::metadata(&kept)
        .expect("meta")
        .modified()
        .expect("mtime");

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert_eq!(rig.names("Downloads/ps4"), ["Game.ok", "Pack.zip"]);
    assert_eq!(fs::read_to_string(&kept).expect("kept"), "bytes");
    assert!(archive.exists());
    assert_eq!(
        fs::metadata(&kept)
            .expect("meta")
            .modified()
            .expect("mtime"),
        stamp
    );
    assert!(rig.failed("ps4").is_empty() && rig.trashed().is_empty());
    assert!(go.seen.borrow().is_empty());
    assert_eq!(report.unsupported, ["ps3", "ps4", "wiiu"]);
    assert!(
        !rig.path("Downloads/emu-import-failed").exists(),
        "no folder is made for it"
    );
}

#[test]
fn the_folders_come_from_the_intent_and_a_folder_that_is_not_there_is_not_made() {
    let rig = Rig::new();
    let elsewhere = rig.path("Inbox/switch");
    fs::create_dir_all(&elsewhere).expect("folder");
    fs::write(elsewhere.join("Game.ok"), "x").expect("file");
    support::pass::changed_at(
        &elsewhere.join("Game.ok"),
        support::pass::start() - Duration::from_secs(3600),
    );
    rig.put("switch", "Other.ok", "x");

    let report = rig
        .go()
        .importing(&["switch", "ps3"])
        .intent("[import.watch]\nswitch = \"~/Inbox/switch\"\nps3 = \"~/Inbox/ps3\"\n")
        .run();

    assert_eq!(report.done, ["imported Game.ok"]);
    assert_eq!(
        rig.names("Downloads/switch"),
        ["Other.ok"],
        "not a watch folder here"
    );
    assert!(
        !rig.path("Inbox/ps3").exists(),
        "a watch folder is not made by a pass"
    );
}

#[test]
fn an_item_that_cannot_be_moved_is_handled_once_and_the_run_ends() {
    let rig = Rig::new();
    rig.put("switch", "Game.ok", "bytes");
    // A file where the Trash should be: nothing can be trashed.
    fs::create_dir_all(rig.path(".local/share")).expect("share");
    fs::write(rig.path(".local/share/Trash"), "not a folder").expect("blocker");

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert_eq!(go.seen.borrow().len(), 1, "{:?}", go.seen.borrow());
    assert_eq!(report.done, ["imported Game.ok"]);
    assert_eq!(
        rig.names("Downloads/switch"),
        ["Game.ok"],
        "it stays where it is"
    );
    assert_eq!(report.warnings.len(), 1, "{report:?}");
}

#[test]
fn a_failed_path_outside_the_item_is_reported_and_left_where_it_is() {
    let rig = Rig::new();
    rig.put("switch", "Game.ok", "bytes");
    let library = rig.path("Emulation/roms/switch/Kept.nsp");
    fs::create_dir_all(library.parent().expect("parent")).expect("library");
    fs::write(&library, "a game in the library").expect("game");
    let importers = {
        struct Strays(std::path::PathBuf);
        impl emukeep_core::import::pass::Importer for Strays {
            fn import(
                &self,
                _: &std::path::Path,
                _: &str,
                _: &dyn Fn() -> bool,
            ) -> Vec<emukeep_core::import::pass::Found> {
                vec![emukeep_core::import::pass::Found::Failed {
                    path: self.0.clone(),
                    reason: "broken".to_owned(),
                }]
            }
        }
        emukeep_core::import::pass::Importers::none().with("switch", Strays(library.clone()))
    };

    let report = rig.go().importers(importers).run();

    assert!(library.exists(), "the library file is not moved");
    assert_eq!(
        rig.failed("switch"),
        ["Game.ok"],
        "everything found failed, so the item it was handed goes whole, and only it"
    );
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(
        report.warnings.iter().any(|w| w.contains("outside")),
        "{report:?}"
    );
}

#[test]
fn a_folder_whose_every_find_failed_goes_to_the_failed_folder_whole() {
    let rig = Rig::new();
    let folder = rig.watch("switch").join("Some Game");
    fs::create_dir_all(&folder).expect("folder");
    fs::write(folder.join("game.bad"), "x").expect("file");
    fs::write(folder.join("readme.nfo"), "x").expect("file");
    for path in [
        folder.join("game.bad"),
        folder.join("readme.nfo"),
        folder.clone(),
    ] {
        support::pass::changed_at(&path, support::pass::start() - Duration::from_secs(3600));
    }

    let report = rig.go().importing(&["switch"]).run();

    assert_eq!(rig.failed("switch"), ["Some Game"]);
    assert_eq!(
        rig.names("Downloads/emu-import-failed/switch/Some Game"),
        ["game.bad", "readme.nfo"],
        "the folder goes as it was"
    );
    assert!(rig.trashed().is_empty(), "{:?}", rig.trashed());
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].reason, "game.bad is broken");
}
