mod support;

use std::fs;
use std::path::Path;

use emukeep_core::import::pass::{Importer, Importers};
use emukeep_testkit::wiiu::{app_xml, meta_xml};
use emukeep_testkit::{close_folder, reopen_folder};
use support::pass::{Rig, fake_7z};
use support::two_drives;
use support::wiiu::{UPDATE, WiiuHome, settled};

const PARENT: &str = "mlc01/usr/title/0005000e";
const INSTALLED: &str = "mlc01/usr/title/0005000e/10101c00";
const STAGED: &str = "mlc01/usr/title/0005000e/.10101c00.emukeep-new";
const SET_ASIDE: &str = "mlc01/usr/title/0005000e/10101c00 (replaced v16)";

fn importers(home: &WiiuHome) -> Importers {
    Importers::none().with("wiiu", home.importer())
}

fn update_at(home: &WiiuHome, folder: &str, version: u32) {
    home.write(&format!("{folder}/code/app.xml"), &app_xml(UPDATE, version));
    home.write(&format!("{folder}/code/Game.rpx"), &format!("v{version}"));
}

fn installed(home: &WiiuHome) -> String {
    home.read(&format!("{INSTALLED}/code/Game.rpx"))
}

fn download_at(folder: &Path, version: u32) {
    for (path, text) in [
        ("code/app.xml", app_xml(UPDATE, version)),
        ("code/Game.rpx", format!("v{version}")),
        ("meta/meta.xml", meta_xml("Game")),
        ("content/data/pack.bin", "pack".to_owned()),
    ] {
        fs::create_dir_all(folder.join(path).parent().expect("a parent")).expect("dirs");
        fs::write(folder.join(path), text).expect("write");
    }
}

fn watching(folder: &Path) -> String {
    format!("[import.watch]\nwiiu = \"{}\"\n", folder.display())
}

#[test]
fn a_staged_wii_u_update_newer_than_the_installed_one_is_put_in_place_and_survives_the_next_import()
{
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, INSTALLED, 16);
    update_at(&home, STAGED, 48);
    let next = home.folder_download("dl", UPDATE, 32, "Game", true);
    settled(&next);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(installed(&home), "v48", "{report:?}");
    assert_eq!(home.names(PARENT), ["10101c00"]);
    assert_eq!(rig.trashed(), ["10101c00 (replaced v16)", "dl"]);
    assert!(rig.log().contains("v48"), "{}", rig.log());
}

#[test]
fn a_wii_u_title_left_between_the_two_renames_gets_the_staged_update() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, SET_ASIDE, 16);
    update_at(&home, STAGED, 32);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(installed(&home), "v32", "{report:?}");
    assert_eq!(home.names(PARENT), ["10101c00"]);
    assert_eq!(rig.trashed(), ["10101c00 (replaced v16)"]);
}

#[test]
fn a_kill_while_a_copied_wii_u_source_was_removed_leaves_nothing_that_is_imported() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, INSTALLED, 16);
    update_at(&home, STAGED, 32);
    let left = rig.watch("wiiu").join(".emukeep-import-dl");
    download_at(&left, 32);
    fs::remove_dir_all(left.join("content")).expect("half removed");

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(installed(&home), "v32", "{report:?}");
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(rig.names("Downloads/wiiu"), Vec::<String>::new());
    assert_eq!(rig.trashed(), ["10101c00 (replaced v16)"]);
}

#[test]
fn a_staged_wii_u_update_from_an_archive_is_put_in_place_and_the_archive_is_then_held_already() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, INSTALLED, 16);
    update_at(&home, STAGED, 32);
    let extracted = tempfile::tempdir().expect("dir");
    download_at(&extracted.path().join("dl"), 32);
    let seven_zip = fake_7z(
        extracted.path(),
        &format!("cp -R '{}/dl' \"$out/\"", extracted.path().display()),
    );
    rig.put("wiiu", "Patch.zip", "");
    fs::create_dir(rig.watch("wiiu").join(".emukeep-import-old")).expect("scratch");

    let report = rig
        .go()
        .importers(importers(&home))
        .extractor(&seven_zip.program)
        .run();

    assert_eq!(installed(&home), "v32", "{report:?}");
    assert_eq!(report.skipped.len(), 1, "{report:?}");
    assert_eq!(home.names(PARENT), ["10101c00"]);
    assert_eq!(rig.names("Downloads/wiiu"), Vec::<String>::new());
}

#[test]
fn a_kill_after_a_whole_wii_u_copy_and_before_its_rename_lets_the_next_run_import_it() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, INSTALLED, 16);
    update_at(
        &home,
        &format!("{PARENT}/.emukeep-.10101c00.emukeep-new.partial"),
        32,
    );
    let downloads = two_drives(home.home());
    download_at(&downloads.path().join("dl"), 32);
    settled(&downloads.path().join("dl"));

    let report = rig
        .go()
        .intent(&watching(downloads.path()))
        .importers(importers(&home))
        .run();

    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(installed(&home), "v32", "{report:?}");
    assert_eq!(home.names(PARENT), ["10101c00"]);
}

#[test]
fn a_wii_u_source_with_a_read_only_folder_is_imported_once_and_the_update_stays_whole() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, INSTALLED, 16);
    let downloads = two_drives(home.home());
    let source = downloads.path().join("dl");
    download_at(&source, 32);
    settled(&source);
    close_folder(&source.join("content/data"));
    let intent = watching(downloads.path());

    let report = rig.go().intent(&intent).importers(importers(&home)).run();
    let failed = rig.failed("wiiu");
    let later = rig.go().intent(&intent).importers(importers(&home)).run();

    for name in ["dl", ".emukeep-import-dl"] {
        let closed = downloads.path().join(name).join("content/data");
        if closed.is_dir() {
            reopen_folder(&closed);
        }
    }
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(failed, Vec::<String>::new());
    assert!(
        later.done.is_empty() && later.failed.is_empty(),
        "{later:?}"
    );
    assert_eq!(installed(&home), "v32");
    assert_eq!(
        home.read(&format!("{INSTALLED}/content/data/pack.bin")),
        "pack"
    );
}

#[test]
fn a_wii_u_update_still_set_aside_after_its_replacement_goes_to_the_trash() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    update_at(&home, INSTALLED, 32);
    update_at(&home, SET_ASIDE, 16);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(home.names(PARENT), ["10101c00"], "{report:?}");
    assert_eq!(rig.trashed(), ["10101c00 (replaced v16)"]);
}

#[test]
fn a_staged_dump_in_a_folder_below_a_game_path_is_put_in_place() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    home.cemu_settings(
        Some("mlc01"),
        &["wiiu-games", "more-games", "wiiu-games/Sorted"],
    );
    home.installed_dump("Sorted/Patch (replaced v16)", UPDATE, 16);
    home.installed_dump("Sorted/.Patch.emukeep-new", UPDATE, 32);
    home.installed_dump("Sorted/.Patch (2).emukeep-new", UPDATE, 24);
    let second = "../more-games/Other";
    home.installed_dump(second, UPDATE, 48);
    home.installed_dump(&format!("{second} (replaced v32)"), UPDATE, 32);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(home.names("wiiu-games/Sorted"), ["Patch"], "{report:?}");
    assert_eq!(home.names("more-games"), ["Other"], "{report:?}");
    assert!(report.warnings.is_empty(), "{report:?}");
    assert_eq!(
        rig.trashed(),
        [
            ".Patch (2).emukeep-new",
            "Other (replaced v32)",
            "Patch (replaced v16)"
        ]
    );
}

#[test]
fn a_folder_of_the_users_own_that_only_looks_set_aside_is_left_and_nothing_is_said() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    home.installed_dump("Mine", UPDATE, 32);
    home.installed_dump("Mine (replaced v1)", UPDATE, 16);
    home.installed_dump("Yours", UPDATE, 32);
    home.installed_dump("Yours (replaced v16)", support::wiiu::DLC, 16);
    home.write("wiiu-games/Notes (replaced v3)/readme.txt", "mine");
    home.installed_dump("Solo (replaced v16)", UPDATE, 16);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(
        home.names("wiiu-games"),
        [
            "Mine",
            "Mine (replaced v1)",
            "Notes (replaced v3)",
            "Solo (replaced v16)",
            "Yours",
            "Yours (replaced v16)"
        ],
        "{report:?}"
    );
    assert_eq!(rig.log(), "");
}

#[test]
fn a_set_aside_dump_beside_a_newer_one_is_not_taken_for_the_installed_title() {
    let home = WiiuHome::new();
    for name in ["A", "B", "C", "D"] {
        home.installed_dump(&format!("{name} (replaced v16)"), UPDATE, 16);
        home.installed_dump(name, UPDATE, 32);
        let dump = home.dump_download(&format!("new-{name}"), UPDATE, 48, true);

        let found = home.importer().import(&dump, "new", &|| false);

        assert_eq!(
            home.read(&format!("wiiu-games/{name}/00000000.app")),
            "v48",
            "{found:?}"
        );
        assert_eq!(
            home.read(&format!("wiiu-games/{name} (replaced v16)/00000000.app")),
            "old dump"
        );
        for entry in fs::read_dir(home.path("wiiu-games")).expect("list") {
            fs::remove_dir_all(entry.expect("entry").path()).expect("clear");
        }
    }
}
