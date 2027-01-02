mod support;

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::import::pass::{Found, Importer, Importers};
use emukeep_core::import::ps3::{self, Ps3Importer};
use emukeep_core::import::switch::{self, SwitchImporter};
use emukeep_testkit::ps4::{GAME, UPDATE, param_sfo};
use emukeep_testkit::{close_folder, reopen_folder};
use support::pass::Rig;
use support::ps4::{Ps4Home, settled};
use support::two_drives;

const ID: &str = "CUSA03173";

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("dirs");
    fs::write(path, bytes).expect("write");
}

fn patch_in(folder: &Path) -> PathBuf {
    let patch = folder.join("Patch");
    write(
        &patch.join("sce_sys/param.sfo"),
        &param_sfo(ID, UPDATE, "Bloodborne", None, Some("01.10")),
    );
    write(&patch.join("eboot.bin"), b"new eboot");
    write(&patch.join("data/pack.bin"), b"pack");
    patch
}

fn names(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(folder)
        .expect("list")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("utf-8")
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_copied_download_whose_source_cannot_be_removed_counts_as_imported_and_is_never_imported_again()
{
    if rustix::process::geteuid().is_root() {
        return;
    }
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    let downloads = two_drives(home.home());
    let patch = patch_in(downloads.path());
    settled(&patch);
    close_folder(&patch.join("data"));
    let intent = format!("[import.watch]\nps4 = \"{}\"\n", downloads.path().display());
    let importers = || Importers::none().with("ps4", home.importer(home.options()));

    let report = rig.go().intent(&intent).importers(importers()).run();
    let later = rig.go().intent(&intent).importers(importers()).run();

    let left = downloads.path().join(".emukeep-import-Patch");
    let after = names(downloads.path());
    if left.is_dir() {
        reopen_folder(&left.join("data"));
    }
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(
        report
            .warnings
            .iter()
            .any(|what| what.contains(".emukeep-import-Patch")),
        "{report:?}"
    );
    assert!(
        later.done.is_empty() && later.failed.is_empty(),
        "{later:?}"
    );
    assert_eq!(after, [".emukeep-import-Patch"]);
    assert_eq!(home.read("games/CUSA03173-UPDATE/data/pack.bin"), "pack");
    assert_eq!(home.read("games/CUSA03173-UPDATE/eboot.bin"), "new eboot");
}

#[test]
fn a_copied_download_that_cannot_be_renamed_fails_with_the_library_as_before_and_the_source_whole()
{
    if rustix::process::geteuid().is_root() {
        return;
    }
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, Some("01.09"));
    let downloads = two_drives(home.home());
    let closed = downloads.path().join("closed");
    let patch = patch_in(&closed);
    close_folder(&closed);

    let found = home.import(home.options(), &patch, "Patch");

    reopen_folder(&closed);
    assert!(
        matches!(found.as_slice(), [Found::Failed { reason, .. }] if reason.contains("cannot be removed")),
        "{found:?}"
    );
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
    assert_eq!(home.read("games/CUSA03173-UPDATE/eboot.bin"), "old eboot");
    assert_eq!(names(&closed), ["Patch"]);
    assert_eq!(names(&patch), ["data", "eboot.bin", "sce_sys"]);
}

#[test]
fn a_partial_folder_a_killed_run_left_beside_the_destination_is_cleared_and_the_item_imported() {
    let home = Ps4Home::new();
    let downloads = two_drives(home.home());
    let game = downloads.path().join("Game");
    write(
        &game.join("sce_sys/param.sfo"),
        &param_sfo(ID, GAME, "Game", None, Some("01.00")),
    );
    write(&game.join("eboot.bin"), b"eboot");
    home.write("games/.emukeep-CUSA03173.partial/eboot.bin", "half");

    let found = home
        .importer(home.options())
        .import(&game, "Game", &|| false);

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("games"), ["CUSA03173"]);
    assert_eq!(home.read("games/CUSA03173/eboot.bin"), "eboot");
}

#[test]
fn a_partial_file_a_killed_run_left_beside_the_destination_is_cleared_and_the_item_imported() {
    let home = support::wiiu::WiiuHome::new();
    let downloads = two_drives(home.home());
    let image = downloads.path().join("Game.wua");
    write(&image, b"image");
    home.write("roms/wiiu/.emukeep-Game.wua.partial", "half");

    let found = home.import(&image, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("roms/wiiu"), ["Game.wua"]);
    assert_eq!(home.read("roms/wiiu/Game.wua"), "image");
}

#[test]
fn what_is_left_of_a_source_inside_an_item_is_imported_for_no_system() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    let item = home.path("Downloads/ps4/Pack");
    let left = item.join(".emukeep-import-Unit");
    for file in [
        "sce_sys/param.sfo",
        "PS3_GAME/PARAM.SFO",
        "code/app.xml",
        "meta/meta.xml",
        "title.tmd",
        "Game.nsp",
        "Game.pkg",
        "Game.wua",
        "Game.iso",
    ] {
        write(&left.join(file), b"left");
    }
    let registry = || home.registry();
    let importers: [(&str, Box<dyn Importer>); 4] = [
        ("ps4", Box::new(home.importer(home.options()))),
        (
            "wiiu",
            Box::new(support::wiiu::WiiuHome::in_home(&rig.home()).importer()),
        ),
        (
            "ps3",
            Box::new(Ps3Importer::new(
                registry(),
                Box::new(support::ps3::Running(Vec::new())),
                ps3::Options {
                    ps3dec: Err("none".to_owned()),
                    seven_zip: None,
                    waits: ps3::Waits::default(),
                },
            )),
        ),
        (
            "switch",
            Box::new(SwitchImporter::new(
                registry(),
                switch::Options {
                    keep_old_updates: false,
                    nsz: Err("none".to_owned()),
                },
            )),
        ),
    ];

    for (system, importer) in importers {
        assert_eq!(importer.import(&item, "Pack", &|| false), [], "{system}");
    }
}
