//! NUS dumps (`title.tmd` and `.app` files): moved whole into Cemu's first game path, with the
//! title id and version of the header of `title.tmd`, and the version rules of the MLC.

mod support;

use emukeep_core::import::pass::Found;
use support::wiiu::{DLC, GAME, UPDATE, WiiuHome};

fn imported(found: &[Found]) -> &str {
    match found {
        [Found::Imported(what)] => what,
        other => panic!("not one import: {other:?}"),
    }
}

fn failed(found: &[Found]) -> &str {
    match found {
        [Found::Failed { reason, .. }] => reason,
        other => panic!("not one failure: {other:?}"),
    }
}

#[test]
fn a_dump_goes_whole_to_the_first_game_path_and_a_base_game_gets_an_entry_named_from_the_download()
{
    let home = WiiuHome::new();
    let dump = home.dump_download("Some Dump", GAME, 32, true);

    let found = home.import(&dump, "Clean Name");

    assert!(imported(&found).contains("Clean Name.wiiu"), "{found:?}");
    for file in ["title.tmd", "00000000.app", "title.tik"] {
        assert!(
            home.path(&format!("wiiu-games/Some Dump/{file}")).is_file(),
            "{file}"
        );
    }
    assert!(!dump.exists(), "it was moved");
    assert_eq!(home.read("roms/wiiu/Clean Name.wiiu"), GAME);
    assert!(
        !home.path("mlc01/usr").exists(),
        "an encrypted dump cannot live in the MLC"
    );
}

#[test]
fn an_update_and_a_dlc_dump_go_to_the_game_path_with_no_entry() {
    let home = WiiuHome::new();
    imported(&home.import(&home.dump_download("up", UPDATE, 16, true), "up"));
    imported(&home.import(&home.dump_download("dlc", DLC, 3, true), "dlc"));

    assert_eq!(home.names("wiiu-games"), ["dlc", "up"]);
    assert!(home.names("roms/wiiu").is_empty());
}

#[test]
fn a_dump_with_no_ticket_fails_saying_so_and_stays_where_it_is() {
    let home = WiiuHome::new();
    let dump = home.dump_download("dl", GAME, 32, false);

    let found = home.import(&dump, "dl");

    assert!(failed(&found).contains("title.tik"), "{found:?}");
    assert!(dump.join("title.tmd").is_file());
    assert!(home.names("wiiu-games").is_empty());
}

#[test]
fn a_dump_with_no_app_files_or_a_cut_short_tmd_fails() {
    let home = WiiuHome::new();
    let none = home.dump_download("none", GAME, 32, true);
    std::fs::remove_file(none.join("00000000.app")).expect("remove");
    assert!(failed(&home.import(&none, "none")).contains(".app"));

    let short = home.dump_download("short", GAME, 32, true);
    home.write_bytes("Downloads/wiiu/short/title.tmd", &[0, 1, 0, 4, 0]);
    assert!(failed(&home.import(&short, "short")).contains("cut short"));
}

#[test]
fn cemu_with_no_game_path_fails_naming_the_setting_and_a_decrypted_folder_still_installs() {
    let home = WiiuHome::new();
    home.cemu_settings(Some("mlc01"), &[]);
    let dump = home.dump_download("dl", GAME, 32, true);
    let folder = home.folder_download("folder", UPDATE, 1, "G", true);

    let found = home.import(&dump, "dl");

    let reason = failed(&found);
    assert!(reason.contains("lists no game path"), "{reason}");
    assert!(reason.contains("Game paths"), "{reason}");
    assert!(dump.exists());
    imported(&home.import(&folder, "folder"));
}

#[test]
fn a_game_path_that_is_not_there_fails_with_the_reason() {
    let home = WiiuHome::new();
    std::fs::remove_dir(home.path("wiiu-games")).expect("remove");
    let dump = home.dump_download("dl", GAME, 32, true);

    let found = home.import(&dump, "dl");

    assert!(failed(&found).contains("game path"), "{found:?}");
    assert!(failed(&found).contains("was not found"), "{found:?}");
}

#[test]
fn a_newer_dump_replaces_the_installed_one_in_place_which_goes_to_the_trash() {
    let home = WiiuHome::new();
    home.installed_dump("Kept Name", UPDATE, 16);
    let dump = home.dump_download("dl", UPDATE, 32, true);

    let found = home.import(&dump, "dl");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(matches!(&found[0], Found::Imported(what) if what.contains("v32 replaced v16")));
    let Found::Superseded { path, .. } = &found[1] else {
        panic!("the old one is superseded: {found:?}");
    };
    assert_eq!(home.read("wiiu-games/Kept Name/00000000.app"), "v32");
    assert_eq!(
        std::fs::read_to_string(path.join("00000000.app")).expect("whole"),
        "old dump"
    );
    assert_eq!(path.parent().expect("a parent"), home.path("wiiu-games"));
}

#[test]
fn the_same_version_or_an_older_one_is_already_in_the_library_and_the_dump_is_not_moved() {
    let home = WiiuHome::new();
    home.installed_dump("Dump", UPDATE, 32);
    let same = home.dump_download("same", UPDATE, 32, true);
    let older = home.dump_download("older", UPDATE, 31, true);

    assert!(matches!(
        home.import(&same, "same").as_slice(),
        [Found::AlreadyInLibrary(_)]
    ));
    let found = home.import(&older, "older");
    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)] if what.contains("v32 is installed")),
        "{found:?}"
    );
    assert_eq!(home.names("wiiu-games"), ["Dump"]);
    assert!(same.exists() && older.exists());
}

#[test]
fn the_installed_dump_is_found_anywhere_under_the_game_path_and_a_taken_name_gets_a_number() {
    let home = WiiuHome::new();
    home.installed_dump("deep/er/Old", UPDATE, 16);
    let newer = home.dump_download("dl", UPDATE, 32, true);
    imported(&home.import(&newer, "dl")[..1]);
    assert_eq!(home.read("wiiu-games/deep/er/Old/00000000.app"), "v32");

    let other = home.dump_download("deep", "0005000e10101d00", 1, true);
    let found = home.import(&other, "deep");
    imported(&found);
    assert_eq!(home.names("wiiu-games"), ["deep", "deep (2)"]);
}
