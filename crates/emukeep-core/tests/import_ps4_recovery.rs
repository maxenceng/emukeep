mod support;

use std::fs;
use std::path::Path;

use emukeep_core::import::pass::Importers;
use emukeep_testkit::ps4::{UPDATE, param_sfo, pkg};
use emukeep_testkit::{close_folder, reopen_folder};
use support::pass::{Rig, fake_7z};
use support::ps4::{Ps4Home, Tool, settled};
use support::two_drives;

const ID: &str = "CUSA03173";
const STAGED: &str = "games/.CUSA03173-UPDATE.emukeep-new";
const SET_ASIDE: &str = "games/CUSA03173-UPDATE (replaced 01.09)";
const INSTALLED: &str = "games/CUSA03173-UPDATE";

fn importers(home: &Ps4Home) -> Importers {
    Importers::none().with("ps4", home.importer(home.options()))
}

fn update_at(home: &Ps4Home, folder: &str, version: &str) {
    home.write_bytes(
        &format!("{folder}/sce_sys/param.sfo"),
        &param_sfo(ID, UPDATE, "Bloodborne", None, Some(version)),
    );
    home.write(&format!("{folder}/eboot.bin"), version);
}

#[test]
fn a_staged_update_newer_than_the_installed_one_is_put_in_place_when_the_next_run_starts() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, INSTALLED, "01.09");
    update_at(&home, STAGED, "01.11");

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(
        home.read(&format!("{INSTALLED}/eboot.bin")),
        "01.11",
        "{report:?}"
    );
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
    assert_eq!(rig.trashed(), ["CUSA03173-UPDATE (replaced 01.09)"]);
    assert!(rig.log().contains("01.11"), "{}", rig.log());
}

#[test]
fn a_staged_update_is_not_deleted_when_an_older_one_is_imported_next() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, INSTALLED, "01.09");
    update_at(&home, STAGED, "01.11");
    let next = home.update_download("Patch", ID, "Bloodborne", "01.10");
    settled(&next);

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(
        home.read(&format!("{INSTALLED}/eboot.bin")),
        "01.11",
        "{report:?}"
    );
}

#[test]
fn a_title_left_between_the_two_renames_gets_the_staged_update_and_the_old_one_is_trashed() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, SET_ASIDE, "01.09");
    update_at(&home, STAGED, "01.11");

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(
        home.read(&format!("{INSTALLED}/eboot.bin")),
        "01.11",
        "{report:?}"
    );
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
    assert_eq!(rig.trashed(), ["CUSA03173-UPDATE (replaced 01.09)"]);
}

fn download_at(folder: &Path, version: &str) {
    for (path, bytes) in [
        (
            "sce_sys/param.sfo",
            param_sfo(ID, UPDATE, "Bloodborne", None, Some(version)),
        ),
        ("eboot.bin", version.as_bytes().to_vec()),
        ("data/pack.bin", b"pack".to_vec()),
    ] {
        fs::create_dir_all(folder.join(path).parent().expect("a parent")).expect("dirs");
        fs::write(folder.join(path), bytes).expect("write");
    }
}

fn watching(folder: &Path) -> String {
    format!("[import.watch]\nps4 = \"{}\"\n", folder.display())
}

fn left_staged(rig: &Rig) -> Ps4Home {
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, INSTALLED, "01.09");
    update_at(&home, STAGED, "01.11");
    home
}

fn the_staged_one_is_installed(home: &Ps4Home, rig: &Rig) {
    assert_eq!(home.read(&format!("{INSTALLED}/eboot.bin")), "01.11");
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
    assert!(
        rig.trashed()
            .contains(&"CUSA03173-UPDATE (replaced 01.09)".to_owned()),
        "{:?}",
        rig.trashed()
    );
}

#[test]
fn a_kill_while_a_copied_source_was_removed_leaves_nothing_that_is_imported() {
    let rig = Rig::new();
    let home = left_staged(&rig);
    let left = rig.watch("ps4").join(".emukeep-import-Patch");
    download_at(&left, "01.11");
    fs::remove_file(left.join("eboot.bin")).expect("half removed");

    let report = rig.go().importers(importers(&home)).run();

    the_staged_one_is_installed(&home, &rig);
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
}

#[test]
fn a_staged_update_from_a_package_is_put_in_place_and_the_package_is_then_held_already() {
    let rig = Rig::new();
    let home = left_staged(&rig);
    let sfo = param_sfo(ID, UPDATE, "Bloodborne", None, Some("01.11"));
    home.tool(&Tool::Extracts {
        name: "Patch",
        files: &[("sce_sys/param.sfo", &sfo), ("eboot.bin", b"01.11")],
    });
    settled(&home.download("Patch.pkg", &pkg(1000)));
    fs::create_dir(rig.watch("ps4").join(".emukeep-import-old")).expect("scratch");

    let report = rig.go().importers(importers(&home)).run();

    the_staged_one_is_installed(&home, &rig);
    assert_eq!(report.skipped.len(), 1, "{report:?}");
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
}

#[test]
fn a_staged_update_from_an_archive_is_put_in_place_and_the_archive_is_then_held_already() {
    let rig = Rig::new();
    let home = left_staged(&rig);
    let extracted = tempfile::tempdir().expect("dir");
    download_at(&extracted.path().join("Patch"), "01.11");
    let seven_zip = fake_7z(
        extracted.path(),
        &format!("cp -R '{}/Patch' \"$out/\"", extracted.path().display()),
    );
    rig.put("ps4", "Patch.zip", "");

    let report = rig
        .go()
        .importers(importers(&home))
        .extractor(&seven_zip.program)
        .run();

    the_staged_one_is_installed(&home, &rig);
    assert_eq!(report.skipped.len(), 1, "{report:?}");
    assert_eq!(rig.names("Downloads/ps4"), Vec::<String>::new());
}

#[test]
fn a_kill_after_a_whole_copy_and_before_its_rename_lets_the_next_run_import_it() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, INSTALLED, "01.09");
    update_at(
        &home,
        "games/.emukeep-.CUSA03173-UPDATE.emukeep-new.partial",
        "01.11",
    );
    let downloads = two_drives(home.home());
    download_at(&downloads.path().join("Patch"), "01.11");
    settled(&downloads.path().join("Patch"));

    let report = rig
        .go()
        .intent(&watching(downloads.path()))
        .importers(importers(&home))
        .run();

    assert!(report.failed.is_empty(), "{report:?}");
    the_staged_one_is_installed(&home, &rig);
}

#[test]
fn a_source_with_a_read_only_folder_is_imported_once_and_the_update_stays_whole() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, INSTALLED, "01.09");
    let downloads = two_drives(home.home());
    let source = downloads.path().join("Patch");
    download_at(&source, "01.11");
    settled(&source);
    close_folder(&source.join("data"));
    let intent = watching(downloads.path());

    let report = rig.go().intent(&intent).importers(importers(&home)).run();
    let failed = rig.failed("ps4");
    let later = rig.go().intent(&intent).importers(importers(&home)).run();

    for name in ["Patch", ".emukeep-import-Patch"] {
        let closed = downloads.path().join(name).join("data");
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
    the_staged_one_is_installed(&home, &rig);
    assert_eq!(home.read(&format!("{INSTALLED}/data/pack.bin")), "pack");
}

#[test]
fn an_update_still_set_aside_after_its_replacement_goes_to_the_trash() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    update_at(&home, INSTALLED, "01.11");
    update_at(&home, SET_ASIDE, "01.09");

    let report = rig.go().importers(importers(&home)).run();

    the_staged_one_is_installed(&home, &rig);
    assert!(
        report.done.is_empty() && report.warnings.is_empty(),
        "{report:?}"
    );
}
