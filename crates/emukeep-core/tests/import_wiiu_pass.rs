//! The Wii U importer under the import pass: a watched `wiiu` folder; what is imported or already
//! there goes to the Trash, what failed to the failed folder, and a replaced title goes to the
//! Trash with nothing deleted.

mod support;

use emukeep_core::import::pass::Importers;
use support::pass::Rig;
use support::wiiu::{DLC, GAME, UPDATE, WiiuHome, settled};

fn importers(home: &WiiuHome) -> Importers {
    Importers::none().with("wiiu", home.importer())
}

#[test]
fn a_watched_folder_of_each_kind_is_imported_what_failed_is_kept_and_the_sources_are_trashed() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    let game = home.folder_download("Game", GAME, 32, "Super Game", true);
    let update = home.folder_download("Update", UPDATE, 16, "Super Game", true);
    let dump = home.dump_download("Dlc Dump", DLC, 3, true);
    let image = home.download("Other.wua", b"image");
    let bad = home.folder_download("Bad", "0005001010004000", 1, "System", true);
    for item in [&game, &update, &dump, &image, &bad] {
        settled(item);
    }

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.done.len(), 4, "{report:?}");
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(
        home.path("mlc01/usr/title/00050000/10101c00/code/Game.rpx")
            .is_file()
    );
    assert!(
        home.path("mlc01/usr/title/0005000e/10101c00/code/Game.rpx")
            .is_file()
    );
    assert!(home.path("wiiu-games/Dlc Dump/title.tmd").is_file());
    assert_eq!(home.names("roms/wiiu"), ["Other.wua", "Super Game.wiiu"]);
    assert_eq!(rig.failed("wiiu"), ["Bad"]);
    assert_eq!(rig.names("Downloads/wiiu"), Vec::<String>::new());
}

#[test]
fn a_title_already_installed_has_its_source_trashed_and_a_replaced_one_goes_to_the_trash() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    home.installed_title(UPDATE, 16);
    home.installed_title(DLC, 3);
    let newer = home.folder_download("Update", UPDATE, 32, "G", true);
    let same = home.folder_download("Dlc", DLC, 3, "G", false);
    for item in [&newer, &same] {
        settled(item);
    }

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(report.skipped.len(), 1, "{report:?}");
    let trashed = rig.trashed();
    assert!(trashed.contains(&"Dlc".to_owned()), "{trashed:?}");
    assert!(
        trashed.contains(&"10101c00 (replaced v16)".to_owned()),
        "{trashed:?}"
    );
    assert_eq!(home.names("mlc01/usr/title/0005000e"), ["10101c00"]);
}

#[test]
fn a_cemu_that_runs_leaves_the_items_in_the_watch_folder_untouched() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    let game = home.folder_download("Game", GAME, 32, "G", true);
    settled(&game);
    let importer = home.importer_with(Box::new(support::ps3::Running(vec!["Cemu"])));

    let report = rig
        .go()
        .importers(Importers::none().with("wiiu", importer))
        .run();

    assert!(report.done.is_empty(), "{report:?}");
    assert_eq!(rig.names("Downloads/wiiu"), ["Game"]);
    assert!(!home.path("mlc01/usr").exists());
}
