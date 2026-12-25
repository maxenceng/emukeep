//! PSN packages: installed by RPCS3, judged on disk whatever RPCS3 exits with, and a base game
//! given a serial file and a game list entry that ES-DE starts by serial.

mod support;

use std::time::Duration;

use emukeep_core::import::pass::{Found, Importer};
use emukeep_core::import::ps3::Waits;
use emukeep_testkit::ps3::{GAME_DATA, GAME_EXEC, game_sfo, pkg, ps4_pkg};
use support::ps3::{Install, Ps3Home, options};

const ID: &str = "UP0001-NPUB30133_00-0000000000000001";

fn sfo() -> Vec<u8> {
    game_sfo("NPUB30133", "Game From SFO", "HG", "01.00")
}

fn installs_game(home: &Ps3Home) {
    home.install(&Install::Game {
        id: "NPUB30133",
        sfo: &sfo(),
        eboot: true,
    });
}

fn imported(found: &[Found]) -> &str {
    match found {
        [Found::Imported(what)] => what,
        other => panic!("not one import: {other:?}"),
    }
}

#[test]
fn a_package_is_installed_headless_alone_with_its_licence_and_edat_copied_whatever_rpcs3_exits_with()
 {
    let home = Ps3Home::new();
    installs_game(&home);
    let folder = home.path("Downloads/ps3/Game");
    home.write_bytes(
        "Downloads/ps3/Game/Game.pkg",
        &pkg(ID, Some(GAME_EXEC), false),
    );
    home.write_bytes(&format!("Downloads/ps3/Game/{ID}.rap"), &[7u8; 16]);
    home.write_bytes("Downloads/ps3/Game/Game.edat", b"edat");

    let found = home.import(options(), &folder, "Game");

    imported(&found);
    let calls = home.rpcs3_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(
        calls[0].starts_with("--headless --installpkg "),
        "{calls:?}"
    );
    assert_eq!(home.handed(), ["Game.pkg"]);
    assert_eq!(
        std::fs::read(home.path(&format!("hdd0/home/00000001/exdata/{ID}.rap"))).expect("rap"),
        [7u8; 16]
    );
    assert_eq!(home.read("hdd0/home/00000001/exdata/Game.edat"), "edat");
    let mut left = home.names("Downloads/ps3/Game");
    left.sort();
    assert_eq!(
        left,
        ["Game.edat", "Game.pkg", &format!("{ID}.rap")],
        "nothing is staged beside the package"
    );
}

#[test]
fn a_different_licence_of_the_same_name_in_rpcs3_fails_the_package_before_rpcs3_runs() {
    let home = Ps3Home::new();
    installs_game(&home);
    home.write_bytes(&format!("hdd0/home/00000001/exdata/{ID}.rap"), &[1u8; 16]);
    let folder = home.path("Downloads/ps3/Game");
    home.write_bytes(
        "Downloads/ps3/Game/Game.pkg",
        &pkg(ID, Some(GAME_EXEC), false),
    );
    home.write_bytes(&format!("Downloads/ps3/Game/{ID}.rap"), &[7u8; 16]);

    let found = home.import(options(), &folder, "Game");

    match found.as_slice() {
        [Found::Failed { reason, .. }] => {
            assert!(reason.contains("a different file of that name"), "{reason}");
        }
        other => panic!("not one failure: {other:?}"),
    }
    assert!(home.rpcs3_calls().is_empty());
    assert_eq!(
        std::fs::read(home.path(&format!("hdd0/home/00000001/exdata/{ID}.rap"))).expect("kept"),
        [1u8; 16]
    );
}

#[test]
fn a_failed_install_takes_back_the_licence_and_edat_it_copied_and_leaves_a_short_licence() {
    let home = Ps3Home::new();
    let folder = home.path("Downloads/ps3/Game");
    home.write_bytes(
        "Downloads/ps3/Game/Game.pkg",
        &pkg(ID, Some(GAME_EXEC), false),
    );
    home.write_bytes(&format!("Downloads/ps3/Game/{ID}.rap"), &[7u8; 16]);
    home.write_bytes("Downloads/ps3/Game/Short.rap", &[7u8; 15]);
    home.write_bytes("Downloads/ps3/Game/Game.edat", b"edat");

    let found = home.import(options(), &folder, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Failed { .. }]),
        "{found:?}"
    );
    assert_eq!(home.rpcs3_calls().len(), 1);
    assert!(home.names("hdd0/home/00000001/exdata").is_empty());
}

#[test]
fn a_base_game_gets_a_serial_file_and_an_entry_started_by_serial() {
    let home = Ps3Home::new();
    installs_game(&home);
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    let what = imported(&found);
    assert_eq!(home.read("roms/ps3/Game.ps3"), "NPUB30133");
    let list = home.gamelist();
    assert!(list.contains("<path>./Game.ps3</path>"), "{list}");
    assert!(list.contains("<name>Game</name>"), "{list}");
    assert!(
        list.contains("<altemulator>RPCS3 Game Serial (Standalone)</altemulator>"),
        "{list}"
    );
    assert!(what.contains("no licence"), "{what}");
}

#[test]
fn a_base_game_with_its_licence_says_nothing_of_licences() {
    let home = Ps3Home::new();
    installs_game(&home);
    let folder = home.path("Downloads/ps3/Game");
    home.write_bytes(
        "Downloads/ps3/Game/Game.pkg",
        &pkg(ID, Some(GAME_EXEC), false),
    );
    home.write_bytes(&format!("Downloads/ps3/Game/{ID}.rap"), &[7u8; 16]);

    let found = home.import(options(), &folder, "Game");

    assert!(!imported(&found).contains("licence"), "{found:?}");
}

#[test]
fn an_update_is_installed_and_gets_no_entry() {
    let home = Ps3Home::new();
    home.install(&Install::Game {
        id: "NPUB30133",
        sfo: &game_sfo("NPUB30133", "Game", "GD", "01.02"),
        eboot: false,
    });
    let path = home.download("Update.pkg", &pkg(ID, Some(GAME_DATA), false));

    let found = home.import(options(), &path, "Update");

    assert!(
        imported(&found).contains("update 01.02 of NPUB30133"),
        "{found:?}"
    );
    assert!(home.names("roms/ps3").is_empty());
    assert_eq!(home.gamelist(), "");
}

#[test]
fn dlc_over_an_installed_game_is_judged_by_what_rpcs3_wrote_and_logged_with_its_content_id() {
    let home = Ps3Home::new();
    home.write_bytes("hdd0/game/NPUB30133/PARAM.SFO", &sfo());
    home.write("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN", "SCE\0");
    home.install(&Install::Content { id: "NPUB30133" });
    let dlc = "UP0001-NPUB30133_00-DLC0000000000001";
    let path = home.download("DLC.pkg", &pkg(dlc, Some(GAME_DATA), false));

    let found = home.import(options(), &path, "DLC");

    assert!(imported(&found).contains(dlc), "{found:?}");
}

#[test]
fn an_update_rpcs3_did_not_install_over_an_installed_game_fails() {
    let home = Ps3Home::new();
    home.write_bytes("hdd0/game/NPUB30133/PARAM.SFO", &sfo());
    home.write("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN", "SCE\0");
    filetime_back(&home.path("hdd0/game/NPUB30133"));
    let path = home.download("Update.pkg", &pkg(ID, Some(GAME_DATA), false));

    let found = home.import(options(), &path, "Update");

    assert!(
        matches!(found.as_slice(), [Found::Failed { .. }]),
        "{found:?}"
    );
    assert!(
        home.path("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN").is_file(),
        "the installed game is left alone"
    );
}

/// Sets everything under `folder` to an hour ago, as a game installed earlier is.
fn filetime_back(folder: &std::path::Path) {
    let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let mut pending = vec![folder.to_owned()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).expect("list") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .expect("open")
                    .set_modified(hour_ago)
                    .expect("set the time");
            }
        }
    }
}

#[test]
fn nothing_installed_fails_with_rpcs3_s_last_error_and_its_log() {
    let home = Ps3Home::new();
    home.install(&Install::Nothing {
        error: "PKG: PKG file size mismatch (pkg_size=0x5f7620)",
    });
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    let [
        Found::Failed {
            path: failed,
            reason,
        },
    ] = found.as_slice()
    else {
        panic!("{found:?}");
    };
    assert_eq!(failed, &path);
    assert!(
        reason.contains("GUI: Cannot install invalid package"),
        "{reason}"
    );
    assert!(
        reason.contains(&home.path(".cache/rpcs3/RPCS3.log").display().to_string()),
        "{reason}"
    );
    assert!(!home.path("hdd0/game/NPUB30133").exists());
    assert!(home.names("roms/ps3").is_empty());
}

#[test]
fn a_base_game_whose_eboot_rpcs3_did_not_install_fails_and_what_it_wrote_goes() {
    let home = Ps3Home::new();
    home.install(&Install::Game {
        id: "NPUB30133",
        sfo: &sfo(),
        eboot: false,
    });
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Failed { .. }]),
        "{found:?}"
    );
    assert!(!home.path("hdd0/game/NPUB30133").exists());
}

#[test]
fn a_ps4_package_and_a_file_that_is_no_package_fail_without_rpcs3() {
    let home = Ps3Home::new();
    let ps4 = home.download("Game4.pkg", &ps4_pkg());
    let zip = home.download("Game.pkg", b"PK\x03\x04 a zip in disguise");

    let reasons: Vec<String> = [ps4, zip]
        .iter()
        .map(|path| match home.import(options(), path, "x").as_slice() {
            [Found::Failed { reason, .. }] => reason.clone(),
            other => panic!("{other:?}"),
        })
        .collect();

    assert_eq!(reasons[0], "this is a PS4 package, not PS3");
    assert!(
        reasons[1].starts_with("not a PS3 package"),
        "{}",
        reasons[1]
    );
    assert!(home.rpcs3_calls().is_empty());
}

#[test]
fn a_truncated_package_fails_without_rpcs3() {
    let home = Ps3Home::new();
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), true));

    let found = home.import(options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Failed { reason, .. }] if reason.contains("truncated")),
        "{found:?}"
    );
    assert!(home.rpcs3_calls().is_empty());
}

#[test]
fn an_install_that_does_not_finish_in_time_is_stopped_and_fails_with_the_cap() {
    let home = Ps3Home::new();
    home.install(&Install::Hangs);
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));
    let mut options = options();
    options.waits = Waits {
        install: Duration::from_secs(1),
        ..Waits::default()
    };
    let began = std::time::Instant::now();

    let found = home.import(options, &path, "Game");

    assert!(began.elapsed() < Duration::from_secs(30), "the cap held");
    assert!(
        matches!(found.as_slice(), [Found::Failed { reason, .. }] if reason == "RPCS3 did not finish in 1 second and was stopped"),
        "{found:?}"
    );
}

#[test]
fn an_interrupted_install_is_stopped_and_what_it_wrote_goes() {
    let home = Ps3Home::new();
    home.install(&Install::Hangs);
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));
    let asked = std::cell::Cell::new(0);
    let interrupted = || {
        asked.set(asked.get() + 1);
        asked.get() > 5
    };

    let found = home.importer(options()).import(&path, "Game", &interrupted);

    assert_eq!(found, [Found::Interrupted]);
    assert!(path.exists());
    assert!(home.names("roms/ps3").is_empty());
}

#[test]
fn an_installed_game_listed_in_es_de_is_skipped_without_rpcs3() {
    let home = Ps3Home::new();
    home.write_bytes("hdd0/game/NPUB30133/PARAM.SFO", &sfo());
    home.write("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN", "SCE\0");
    home.write("roms/ps3/Old Name.ps3", "NPUB30133\n");
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert!(home.rpcs3_calls().is_empty());
}

#[test]
fn an_entry_that_cannot_be_read_fails_the_game_rather_than_listing_it_twice() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = Ps3Home::new();
    home.write_bytes("hdd0/game/NPUB30133/PARAM.SFO", &sfo());
    home.write("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN", "SCE\0");
    home.write("roms/ps3/Old Name.ps3", "NPUB30133\n");
    let locked = home.path("roms/ps3/Old Name.ps3");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).expect("lock");
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).expect("unlock");
    match found.as_slice() {
        [Found::Failed { reason, .. }] => {
            assert!(reason.contains("Old Name.ps3 cannot be read"), "{reason}");
        }
        other => panic!("not one failure: {other:?}"),
    }
    assert_eq!(home.names("roms/ps3"), ["Old Name.ps3"]);
}

#[test]
fn an_installed_game_with_a_link_that_leads_to_it_is_skipped_and_the_link_is_left() {
    let home = Ps3Home::new();
    home.write_bytes("hdd0/game/NPUB30133/PARAM.SFO", &sfo());
    home.write("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN", "SCE\0");
    std::os::unix::fs::symlink(
        home.path("hdd0/game/NPUB30133"),
        home.path("roms/ps3/Linked.ps3"),
    )
    .expect("link");
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert!(
        std::fs::symlink_metadata(home.path("roms/ps3/Linked.ps3"))
            .expect("there")
            .file_type()
            .is_symlink()
    );
}

#[test]
fn an_installed_game_with_no_entry_gets_only_the_entry() {
    let home = Ps3Home::new();
    home.write_bytes("hdd0/game/NPUB30133/PARAM.SFO", &sfo());
    home.write("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN", "SCE\0");
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    let found = home.import(options(), &path, "Game");

    imported(&found);
    assert!(home.rpcs3_calls().is_empty());
    assert_eq!(home.read("roms/ps3/Game.ps3"), "NPUB30133");
}

#[test]
fn a_taken_name_gets_a_number_and_a_tree_of_several_games_names_each_by_its_title() {
    let home = Ps3Home::new();
    home.write("roms/ps3/Game.ps3", "BLUS00000");
    installs_game(&home);
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));
    home.import(options(), &path, "Game");
    assert_eq!(home.read("roms/ps3/Game (2).ps3"), "NPUB30133");

    let other = Ps3Home::new();
    installs_game(&other);
    let folder = other.path("Downloads/ps3/Pack");
    other.write_bytes("Downloads/ps3/Pack/A.pkg", &pkg(ID, Some(GAME_EXEC), false));
    other.write_bytes("Downloads/ps3/Pack/B.iso", b"not an image");

    other.import(options(), &folder, "Pack");

    assert_eq!(other.read("roms/ps3/Game From SFO.ps3"), "NPUB30133");
}

#[test]
fn the_system_s_emulator_and_other_entries_are_left_as_they_are() {
    let home = Ps3Home::new();
    let before = "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>RPCS3 Shortcut (Standalone)</label>\n</alternativeEmulator>\n<gameList>\n\t<game>\n\t\t<path>./Old.ps3</path>\n\t</game>\n</gameList>\n";
    home.write("ES-DE/gamelists/ps3/gamelist.xml", before);
    installs_game(&home);
    let path = home.download("Game.pkg", &pkg(ID, Some(GAME_EXEC), false));

    home.import(options(), &path, "Game");

    let after = home.gamelist();
    assert!(
        after.starts_with("<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>RPCS3 Shortcut (Standalone)</label>\n</alternativeEmulator>\n<gameList>\n\t<game>\n\t\t<path>./Old.ps3</path>\n\t</game>\n"),
        "{after}"
    );
    assert!(after.contains("<path>./Game.ps3</path>"), "{after}");
}

#[test]
fn a_licence_alone_is_copied_where_rpcs3_reads_it_and_a_short_one_fails() {
    let home = Ps3Home::new();
    let rap = home.download(&format!("{ID}.rap"), &[9u8; 16]);
    let short = home.download("Short.rap", &[9u8; 15]);

    let found = home.import(options(), &rap, "x");
    let failed = home.import(options(), &short, "x");

    imported(&found);
    assert_eq!(
        std::fs::read(home.path(&format!("hdd0/home/00000001/exdata/{ID}.rap"))).expect("copied"),
        [9u8; 16]
    );
    assert!(
        matches!(failed.as_slice(), [Found::Failed { reason, .. }] if reason.contains("16 bytes")),
        "{failed:?}"
    );
    let again = home.import(options(), &rap, "x");
    assert!(
        matches!(again.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{again:?}"
    );
}

#[test]
fn without_rpcs3_the_items_wait_and_the_reason_names_it() {
    let home = Ps3Home::new();
    home.without_rpcs3();

    let why = home.importer(options()).held().expect("held");

    assert!(why.contains("RPCS3 was not found"), "{why}");
}

#[test]
fn with_rpcs3_and_nothing_running_nothing_waits() {
    let home = Ps3Home::new();

    assert_eq!(home.importer(options()).held(), None);
}

#[test]
fn the_items_wait_while_es_de_or_rpcs3_runs_and_not_otherwise() {
    use support::ps3::Running;
    let home = Ps3Home::new();
    let waits = |running: Vec<&'static str>| {
        home.importer_with(options(), Box::new(Running(running)))
            .held()
    };

    assert_eq!(waits(vec!["es-de"]).as_deref(), Some("ES-DE is running"));
    assert_eq!(waits(vec!["rpcs3"]).as_deref(), Some("RPCS3 is running"));
    assert_eq!(waits(vec!["bash", "retroarch"]), None);
}
