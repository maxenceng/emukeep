mod support;

use std::fs;
use std::os::unix::fs::symlink;

use emukeep_core::import::pass::{Importers, Report};
use emukeep_testkit::ps4::{UPDATE as PS4_UPDATE, param_sfo};
use emukeep_testkit::wiiu::app_xml;
use support::pass::Rig;
use support::ps3::Running;
use support::ps4::{Ps4Home, settled};
use support::wiiu::{UPDATE, WiiuHome};

const ID: &str = "CUSA03173";

fn run_wiiu(rig: &Rig, home: &WiiuHome) -> Report {
    rig.go()
        .importers(Importers::none().with("wiiu", home.importer()))
        .run()
}

fn run_ps4(rig: &Rig, home: &Ps4Home) -> Report {
    rig.go()
        .importers(Importers::none().with("ps4", home.importer(home.options())))
        .run()
}

fn ps4_update_at(home: &Ps4Home, folder: &str, version: &str) {
    home.write_bytes(
        &format!("{folder}/sce_sys/param.sfo"),
        &param_sfo(ID, PS4_UPDATE, "Bloodborne", None, Some(version)),
    );
    home.write(&format!("{folder}/eboot.bin"), version);
}

#[test]
fn a_swap_below_a_linked_mlc_folder_is_finished() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    for (folder, version) in [
        ("10101c00 (replaced v16)", 16),
        (".10101c00.emukeep-new", 32),
    ] {
        home.write(
            &format!("big-drive/{folder}/code/app.xml"),
            &app_xml(UPDATE, version),
        );
    }
    fs::create_dir_all(home.path("mlc01/usr/title")).expect("mlc");
    symlink(
        home.path("big-drive"),
        home.path("mlc01/usr/title/0005000e"),
    )
    .expect("link");

    let report = run_wiiu(&rig, &home);

    assert_eq!(home.names("big-drive"), ["10101c00"], "{report:?}");
    assert_eq!(rig.trashed(), ["10101c00 (replaced v16)"]);
}

#[test]
fn a_swap_of_a_dump_that_is_itself_a_game_path_is_finished_beside_it() {
    for installed in [false, true] {
        let rig = Rig::new();
        let home = WiiuHome::in_home(&rig.home());
        home.cemu_settings(Some("mlc01"), &["wiiu-games/Patch"]);
        let old = if installed {
            "Patch"
        } else {
            "Patch (replaced v16)"
        };
        home.installed_dump(old, UPDATE, 16);
        home.installed_dump(".Patch.emukeep-new", UPDATE, 32);
        home.installed_dump("Other", UPDATE, 32);
        home.installed_dump("Other (replaced v16)", UPDATE, 16);

        let report = run_wiiu(&rig, &home);

        assert_eq!(
            home.names("wiiu-games"),
            ["Other", "Other (replaced v16)", "Patch"],
            "{report:?}"
        );
        assert_eq!(rig.trashed(), ["Patch (replaced v16)"]);
        assert!(report.warnings.is_empty(), "{report:?}");
    }
}

#[test]
fn a_dump_set_aside_beside_a_staged_one_that_cannot_be_read_is_put_back() {
    let rig = Rig::new();
    let home = WiiuHome::in_home(&rig.home());
    home.installed_dump("Patch (replaced v16)", UPDATE, 16);
    home.write("wiiu-games/.Patch.emukeep-new/title.tmd", "damaged");

    let report = run_wiiu(&rig, &home);

    assert_eq!(
        home.names("wiiu-games"),
        [".Patch.emukeep-new", "Patch"],
        "{report:?}"
    );
    assert!(rig.log().contains("was put back"), "{}", rig.log());
}

#[test]
fn a_set_aside_update_that_cannot_be_read_is_left_and_named_in_the_log() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.write(
        "games/CUSA03173-UPDATE (replaced 01.09)/sce_sys/param.sfo",
        "damaged",
    );

    let report = run_ps4(&rig, &home);

    assert!(
        matches!(report.warnings.as_slice(), [why] if why.contains("CUSA03173-UPDATE (replaced 01.09)")),
        "{report:?}"
    );
    assert_eq!(
        home.names("games"),
        ["CUSA03173-UPDATE (replaced 01.09)"],
        "{report:?}"
    );
}

#[test]
fn an_update_set_aside_as_a_link_is_put_back() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    ps4_update_at(&home, "big-drive", "01.09");
    symlink(
        home.path("big-drive"),
        home.path("games/CUSA03173-UPDATE (replaced 01.09)"),
    )
    .expect("link");

    let report = run_ps4(&rig, &home);

    assert_eq!(home.names("games"), ["CUSA03173-UPDATE"], "{report:?}");
}

#[test]
fn one_install_dir_reached_by_two_paths_is_judged_once() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    symlink(home.path("games"), home.path("same-games")).expect("link");
    home.shadps4_config(&[("games", true), ("same-games", true)], Some("dlc"));
    ps4_update_at(&home, "games/CUSA03173-UPDATE", "01.09");
    ps4_update_at(&home, "games/.CUSA03173-UPDATE.emukeep-new", "01.11");

    let report = run_ps4(&rig, &home);

    assert!(report.warnings.is_empty(), "{report:?}");
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(home.names("games"), ["CUSA03173-UPDATE"]);
}

#[test]
fn the_log_says_a_staged_update_no_newer_was_not_needed_rather_than_replaced() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    ps4_update_at(&home, "games/CUSA03173-UPDATE", "01.11");
    ps4_update_at(&home, "games/.CUSA03173-UPDATE.emukeep-new", "01.10");

    run_ps4(&rig, &home);

    let log = rig.log();
    assert!(
        log.contains("holds update 01.10, not newer than the installed 01.11"),
        "{log}"
    );
    assert!(!log.contains("was replaced"), "{log}");
}

#[test]
fn a_folder_whose_download_was_imported_before_the_kill_goes_to_the_trash_and_not_to_failed() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    ps4_update_at(&home, "games/CUSA03173-UPDATE", "01.11");
    rig.put("ps4", "Pack/.emukeep-import-Patch/eboot.bin", "left");
    settled(&rig.watch("ps4").join("Pack"));

    let report = run_ps4(&rig, &home);

    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(rig.failed("ps4"), Vec::<String>::new());
    assert_eq!(rig.trashed(), ["Pack"]);
    assert!(
        matches!(report.warnings.as_slice(), [why] if why.contains("check that the game is in ES-DE")),
        "{report:?}"
    );
}

#[test]
fn a_set_aside_update_that_cannot_be_read_is_not_announced_as_waiting_while_held() {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    ps4_update_at(&home, "games/CUSA03173-UPDATE", "01.11");
    home.write(
        "games/CUSA03173-UPDATE (replaced 01.09)/sce_sys/param.sfo",
        "damaged",
    );
    let importer = home.importer_with(home.options(), Box::new(Running(vec!["es-de"])));

    let report = rig
        .go()
        .importers(Importers::none().with("ps4", importer))
        .run();

    assert!(report.held.is_empty(), "{report:?}");
}
