//! The PS4 importer under the import pass: a watched `ps4` folder, an archive, a path named on the
//! command line; what is imported or already there goes to the Trash, what failed to the failed
//! folder, with nothing written outside the library.

mod support;

use emukeep_core::import::pass::Importers;
use emukeep_testkit::ps4::{GAME, UPDATE, param_sfo, pkg, pkg_holding};
use support::pass::{Rig, fake_7z};
use support::ps4::{Ps4Home, Tool, settled};

const ID: &str = "CUSA03173";

fn importers(home: &Ps4Home) -> Importers {
    Importers::none().with("ps4", home.importer(home.options()))
}

#[test]
fn a_watched_folder_of_a_game_an_update_a_dlc_and_a_failure_is_imported_and_the_rest_trashed() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    // The update's name sorts before the game's: it is still handed over after it.
    let game = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");
    let update = home.update_download("A Patch", ID, "Bloodborne", "01.09");
    let dlc = home.dlc_download("Jacket", "CUSA00004", Some("EP9000-CUSA00004_00-JACKET"));
    let bad = home.path("Downloads/ps4/Bad");
    home.write("Downloads/ps4/Bad/sce_sys/param.sfo", "nothing");
    for item in [&game, &update, &dlc, &bad] {
        settled(item);
    }

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.done.len(), 3, "{report:?}");
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(
        !report
            .done
            .iter()
            .any(|what| what.contains("not installed")),
        "{report:?}"
    );
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
    assert!(
        home.path("dlc/CUSA00004/JACKET/sce_sys/param.sfo")
            .is_file()
    );
    assert_eq!(home.read("roms/ps4/Bloodborne.ps4"), ID);
    assert_eq!(rig.failed("ps4"), ["Bad"]);
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
    // What was moved leaves empty folders to trash; nothing of the games is in the Trash.
    assert!(rig.trashed().len() <= 3, "{:?}", rig.trashed());
}

#[test]
fn a_download_folder_holding_an_extracted_update_is_handed_over_after_the_game() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    let game = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");
    // The update sits one folder down, and the download's name sorts before the game's.
    home.update_download("A Patch/CUSA03173-patch", ID, "Bloodborne", "01.09");
    let update = home.path("Downloads/ps4/A Patch");
    for item in [&game, &update] {
        settled(item);
    }

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.done.len(), 2, "{report:?}");
    assert!(
        !report
            .done
            .iter()
            .any(|what| what.contains("not installed")),
        "{report:?}"
    );
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
}

#[test]
fn an_update_package_is_handed_over_after_a_game_package_whatever_the_names() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    let game_sfo = param_sfo(ID, GAME, "Bloodborne", None, Some("01.00"));
    let update_sfo = param_sfo(ID, UPDATE, "Bloodborne", None, Some("01.09"));
    let game: [(&str, &[u8]); 2] = [("sce_sys/param.sfo", &game_sfo), ("eboot.bin", b"g")];
    let update: [(&str, &[u8]); 2] = [("sce_sys/param.sfo", &update_sfo), ("eboot.bin", b"u")];
    home.tool(&Tool::PerPackage(&[
        ("Bloodborne Patch 1.09.pkg", "Patch", &update),
        ("Bloodborne.pkg", "Game", &game),
    ]));
    // A space sorts before a dot: the patch's name comes first.
    let patch = home.download("Bloodborne Patch 1.09.pkg", &pkg_holding(&update_sfo, 0));
    let base = home.download("Bloodborne.pkg", &pkg_holding(&game_sfo, 0));
    for item in [&patch, &base] {
        settled(item);
    }

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.done.len(), 2, "{report:?}");
    assert!(
        !report
            .done
            .iter()
            .any(|what| what.contains("not installed")),
        "{report:?}"
    );
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
}

#[test]
fn a_package_in_the_watch_folder_is_extracted_imported_and_trashed_with_no_scratch_left() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    let files = [
        (
            "sce_sys/param.sfo",
            emukeep_testkit::ps4::param_sfo(ID, "gd", "Pkg Game", None, Some("01.00")),
        ),
        ("eboot.bin", b"eboot".to_vec()),
    ];
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    home.tool(&Tool::Extracts {
        name: "Pkg Game",
        files: &refs,
    });
    let path = home.download("Game.pkg", &pkg(1000));
    settled(&path);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(rig.trashed(), ["Game.pkg"]);
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
}

#[test]
fn a_game_already_in_the_library_has_its_source_trashed() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    home.write("roms/ps4/Mine.ps4", ID);
    let game = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");
    settled(&game);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(report.skipped.len(), 1, "{report:?}");
    assert_eq!(rig.trashed(), ["Bloodborne"]);
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
}

#[test]
fn a_package_from_an_archive_is_extracted_from_the_archive_s_scratch_folder() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    let files = [
        (
            "sce_sys/param.sfo",
            emukeep_testkit::ps4::param_sfo(ID, "gd", "Pkg Game", None, Some("01.00")),
        ),
        ("eboot.bin", b"eboot".to_vec()),
    ];
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    home.tool(&Tool::Extracts {
        name: "Pkg Game",
        files: &refs,
    });
    let package = home.path("fake/inside.pkg");
    std::fs::write(&package, pkg(1000)).expect("package");
    let seven = fake_7z(
        &rig.home(),
        &format!("/bin/cp '{}' \"$out/Game.pkg\"", package.display()),
    );
    rig.put("ps4", "Pack.7z", "");

    let report = rig
        .go()
        .importers(importers(&home))
        .extractor(&seven.program)
        .run();

    assert_eq!(report.done.len(), 1, "{report:?}");
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert_eq!(rig.trashed(), ["Pack.7z"]);
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
}

#[test]
fn a_path_named_on_the_command_line_is_imported_as_a_system_ps4_item() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    let outside = rig.path("elsewhere/Bloodborne");
    std::fs::create_dir_all(outside.parent().expect("a parent")).expect("dir");
    home.write_bytes(
        "elsewhere/Bloodborne/sce_sys/param.sfo",
        &emukeep_testkit::ps4::param_sfo(ID, "gd", "Bloodborne", None, Some("01.00")),
    );
    home.write("elsewhere/Bloodborne/eboot.bin", "eboot");

    let report = rig
        .go()
        .importers(importers(&home))
        .paths(&[&outside], Some("ps4"))
        .run();

    assert_eq!(report.done.len(), 1, "{report:?}");
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
}
