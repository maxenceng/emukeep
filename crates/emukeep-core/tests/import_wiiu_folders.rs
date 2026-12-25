//! Decrypted Wii U folders: installed into Cemu's MLC at `usr/title/<hi>/<lo>` with the title id
//! and version of `code/app.xml`, and a base game gets a `.wiiu` entry in ES-DE's `wiiu` folder.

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
fn a_base_game_is_installed_into_the_mlc_and_gets_a_wiiu_entry_named_from_its_meta() {
    let home = WiiuHome::new();
    let folder = home.folder_download("dl", GAME, 32, "Super Game:\nThe Sequel", true);

    let found = home.import(&folder, "dl");

    let what = imported(&found);
    assert!(what.contains("Super Game The Sequel"), "{what}");
    assert!(
        home.path("mlc01/usr/title/00050000/10101c00/code/Game.rpx")
            .is_file()
    );
    assert!(
        home.path("mlc01/usr/title/00050000/10101c00/content/data.bin")
            .is_file()
    );
    assert!(!folder.exists(), "it was moved");
    assert_eq!(home.names("roms/wiiu"), ["Super Game The Sequel.wiiu"]);
    assert_eq!(home.read("roms/wiiu/Super Game The Sequel.wiiu"), GAME);
}

#[test]
fn an_update_and_dlc_go_to_their_own_title_folders_and_get_no_entry() {
    let home = WiiuHome::new();
    let update = home.folder_download("update", UPDATE, 16, "Super Game", true);
    let dlc = home.folder_download("dlc", DLC, 3, "Super Game DLC", false);

    imported(&home.import(&update, "update"));
    imported(&home.import(&dlc, "dlc"));

    assert!(
        home.path("mlc01/usr/title/0005000e/10101c00/code/Game.rpx")
            .is_file()
    );
    assert!(
        home.path("mlc01/usr/title/0005000c/10101c00/content/data.bin")
            .is_file()
    );
    assert!(home.names("roms/wiiu").is_empty());
}

#[test]
fn a_game_with_no_long_name_takes_the_name_of_its_download() {
    let home = WiiuHome::new();
    let folder = home.folder_download("dl", GAME, 32, "  ", true);

    imported(&home.import(&folder, "Clean Name"));

    assert_eq!(home.names("roms/wiiu"), ["Clean Name.wiiu"]);
}

#[test]
fn a_tree_of_several_games_names_each_after_its_own_meta_or_folder() {
    let home = WiiuHome::new();
    home.folder_download("Pack/one", GAME, 32, "First", true);
    home.folder_download("Pack/Two_Game", "0005000010101d00", 1, "", true);

    let found = home.import(&home.path("Downloads/wiiu/Pack"), "Pack");

    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(home.names("roms/wiiu"), ["First.wiiu", "Two_Game.wiiu"]);
}

#[test]
fn a_title_type_that_is_not_base_update_or_dlc_fails_with_the_type_and_nothing_is_placed() {
    let home = WiiuHome::new();
    let folder = home.folder_download("dl", "0005001010004000", 1, "System", true);

    let found = home.import(&folder, "dl");

    let reason = failed(&found);
    assert!(reason.contains("00050010"), "{reason}");
    assert!(folder.exists());
    assert!(!home.path("mlc01/usr").exists());
}

#[test]
fn a_base_game_or_update_with_no_rpx_fails_as_an_encrypted_or_incomplete_dump() {
    for id in [GAME, UPDATE] {
        let home = WiiuHome::new();
        let folder = home.folder_download("dl", id, 1, "G", false);

        let found = home.import(&folder, "dl");

        assert!(
            failed(&found).contains("encrypted or incomplete dump?"),
            "{id}: {found:?}"
        );
        assert!(!home.path("mlc01/usr").exists());
        assert!(home.names("roms/wiiu").is_empty());
    }
}

#[test]
fn an_app_xml_with_no_valid_title_id_fails_saying_so() {
    let home = WiiuHome::new();
    let folder = home.folder_download("dl", GAME, 1, "G", true);
    home.write(
        "Downloads/wiiu/dl/code/app.xml",
        "<app><title_id>00050000</title_id><title_version>1</title_version></app>",
    );

    let found = home.import(&folder, "dl");

    assert!(failed(&found).contains("no valid title id"), "{found:?}");
}

#[test]
fn a_newer_version_replaces_the_installed_one_which_goes_to_the_trash() {
    let home = WiiuHome::new();
    home.installed_title(UPDATE, 16);
    let folder = home.folder_download("dl", UPDATE, 32, "G", true);

    let found = home.import(&folder, "dl");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(matches!(&found[0], Found::Imported(what) if what.contains("v32 replaced v16")));
    let Found::Superseded { path, .. } = &found[1] else {
        panic!("the old one is superseded: {found:?}");
    };
    assert_eq!(
        home.read("mlc01/usr/title/0005000e/10101c00/code/Game.rpx"),
        "rpx"
    );
    assert!(
        !home
            .path("mlc01/usr/title/0005000e/10101c00/code/old.rpx")
            .exists()
    );
    assert_eq!(
        std::fs::read_to_string(path.join("code/old.rpx")).expect("the old one is whole"),
        "old"
    );
    assert_eq!(
        path.parent().expect("a parent"),
        home.path("mlc01/usr/title/0005000e")
    );
    assert!(!folder.exists());
}

#[test]
fn the_same_version_is_already_in_the_library_and_an_older_one_says_which_is_installed() {
    let home = WiiuHome::new();
    home.installed_title(UPDATE, 32);
    let same = home.folder_download("same", UPDATE, 32, "G", true);
    let older = home.folder_download("older", UPDATE, 16, "G", true);

    let found = home.import(&same, "same");
    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    let found = home.import(&older, "older");
    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)] if what.contains("v32 is installed")),
        "{found:?}"
    );

    assert!(
        home.path("mlc01/usr/title/0005000e/10101c00/code/old.rpx")
            .is_file()
    );
    assert!(
        same.exists() && older.exists(),
        "the pass trashes them, not the importer"
    );
    assert_eq!(home.names("mlc01/usr/title/0005000e"), ["10101c00"]);
}

#[test]
fn a_title_installed_in_capitals_by_another_tool_is_found_and_not_installed_twice() {
    let home = WiiuHome::new();
    home.write(
        "mlc01/usr/title/00050000/10101C00/code/app.xml",
        &emukeep_testkit::wiiu::app_xml(GAME, 32),
    );
    let folder = home.folder_download("dl", GAME, 32, "G", true);
    home.write("roms/wiiu/Mine.wiiu", GAME);

    let found = home.import(&folder, "dl");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("mlc01/usr/title/00050000"), ["10101C00"]);
}

#[test]
fn an_installed_title_whose_version_cannot_be_read_is_kept_and_the_incoming_one_fails() {
    let home = WiiuHome::new();
    home.write("mlc01/usr/title/0005000e/10101c00/code/app.xml", "garbage");
    let folder = home.folder_download("dl", UPDATE, 32, "G", true);

    let found = home.import(&folder, "dl");

    let reason = failed(&found);
    assert!(reason.contains("the installed one is kept"), "{reason}");
    assert_eq!(
        home.read("mlc01/usr/title/0005000e/10101c00/code/app.xml"),
        "garbage"
    );
    assert!(folder.exists());
}

#[test]
fn two_versions_of_a_title_in_one_tree_are_each_judged_from_what_the_other_left() {
    let home = WiiuHome::new();
    home.folder_download("Pack/a-v16", UPDATE, 16, "G", true);
    home.folder_download("Pack/b-v32", UPDATE, 32, "G", true);

    let found = home.import(&home.path("Downloads/wiiu/Pack"), "Pack");

    assert_eq!(found.len(), 3, "{found:?}");
    assert!(matches!(&found[0], Found::Imported(_)));
    assert!(matches!(&found[1], Found::Imported(what) if what.contains("v32 replaced v16")));
    assert!(matches!(&found[2], Found::Superseded { .. }));
}

#[test]
fn a_game_whose_title_id_a_wiiu_file_holds_gets_no_second_entry() {
    let home = WiiuHome::new();
    home.write("roms/wiiu/Mine.wiiu", &format!("{}\n", GAME.to_uppercase()));
    let folder = home.folder_download("dl", GAME, 32, "G", true);

    let found = home.import(&folder, "dl");

    assert!(imported(&found).contains("Mine.wiiu"), "{found:?}");
    assert_eq!(home.names("roms/wiiu"), ["Mine.wiiu"]);
}

#[test]
fn a_game_with_a_name_that_is_taken_by_another_title_gets_a_number() {
    let home = WiiuHome::new();
    home.write("roms/wiiu/G.wiiu", "0005000010101d00");
    let folder = home.folder_download("dl", GAME, 32, "G", true);

    imported(&home.import(&folder, "dl"));

    assert_eq!(home.names("roms/wiiu"), ["G (2).wiiu", "G.wiiu"]);
}

#[test]
fn when_es_des_wiiu_system_does_not_list_wiiu_a_base_game_fails_whole_and_updates_still_install() {
    let home = WiiuHome::new();
    home.without_the_custom_system();
    let game = home.folder_download("game", GAME, 32, "G", true);
    let update = home.folder_download("update", UPDATE, 16, "G", true);

    let found = home.import(&game, "game");
    let reason = failed(&found);
    assert!(reason.contains(".wiiu"), "{reason}");
    assert!(reason.contains("custom_systems/es_systems.xml"), "{reason}");
    assert!(game.exists());
    assert!(
        !home.path("mlc01/usr/title/00050000").exists(),
        "nothing installed"
    );
    imported(&home.import(&update, "update"));
    assert!(home.path("mlc01/usr/title/0005000e/10101c00").is_dir());
}

#[test]
fn a_base_games_entry_names_the_title_id_command_in_the_game_list_and_an_update_adds_nothing() {
    let home = WiiuHome::new();
    let game = home.folder_download("game", GAME, 32, "G", true);
    let update = home.folder_download("update", UPDATE, 48, "G", true);

    imported(&home.import(&game, "game"));
    let list = home.gamelist();
    assert!(list.contains("<path>./G.wiiu</path>"), "{list}");
    assert!(list.contains("<name>G</name>"), "{list}");
    assert!(
        list.contains("<altemulator>Cemu title id (emukeep)</altemulator>"),
        "{list}"
    );
    assert!(
        !list.contains("<alternativeEmulator>"),
        "the system's own default is left as it is: {list}"
    );

    imported(&home.import(&update, "update"));
    assert_eq!(home.gamelist(), list);
}

#[test]
fn a_wiiu_system_with_no_title_id_command_fails_a_base_game_whole_and_updates_still_install() {
    let home = WiiuHome::new();
    home.without_the_title_id_command();
    let game = home.folder_download("game", GAME, 32, "G", true);
    let update = home.folder_download("update", UPDATE, 16, "G", true);

    let found = home.import(&game, "game");
    let reason = failed(&found);
    assert!(reason.contains("\"Cemu title id (emukeep)\""), "{reason}");
    assert!(game.exists());
    assert!(!home.path("mlc01/usr/title/00050000").exists());
    assert!(home.names("roms/wiiu").is_empty(), "no entry written");
    imported(&home.import(&update, "update"));
}

#[test]
fn without_cemu_or_with_unreadable_settings_a_folder_fails_with_the_reason_and_an_image_still_imports()
 {
    let home = WiiuHome::new();
    let image = home.download("Game.wua", b"abc");
    let folder = home.folder_download("dl", GAME, 32, "G", true);
    home.without_cemu();

    let found = home.import(&folder, "dl");
    assert!(failed(&found).contains("Cemu was not found"), "{found:?}");
    imported(&home.import(&image, "Game"));

    let home = WiiuHome::new();
    let folder = home.folder_download("dl", GAME, 32, "G", true);
    home.write(
        ".config/Cemu/settings.xml",
        "<content><mlc_path>/x</content>",
    );
    let found = home.import(&folder, "dl");
    assert!(
        failed(&found).contains("settings cannot be read"),
        "{found:?}"
    );
}

#[test]
fn an_mlc_that_is_not_there_fails_and_an_empty_mlc_path_is_cemus_default_folder() {
    let home = WiiuHome::new();
    std::fs::remove_dir(home.path("mlc01")).expect("remove");
    let folder = home.folder_download("dl", GAME, 32, "G", true);
    let found = home.import(&folder, "dl");
    assert!(failed(&found).contains("MLC folder"), "{found:?}");

    home.cemu_settings(None, &["wiiu-games"]);
    std::fs::create_dir_all(home.path(".local/share/Cemu/mlc01")).expect("default mlc");
    imported(&home.import(&folder, "dl"));
    assert!(
        home.path(".local/share/Cemu/mlc01/usr/title/00050000/10101c00")
            .is_dir()
    );
}

#[test]
fn a_game_is_installed_whole_from_another_drive() {
    let home = WiiuHome::new();
    let elsewhere = tempfile::tempdir_in("/dev/shm").expect("a folder in /dev/shm");
    let folder = elsewhere.path().join("dl");
    for (path, text) in [
        ("code/app.xml", emukeep_testkit::wiiu::app_xml(GAME, 32)),
        ("code/Game.rpx", "rpx".to_owned()),
        ("meta/meta.xml", emukeep_testkit::wiiu::meta_xml("Far Game")),
    ] {
        std::fs::create_dir_all(folder.join(path).parent().expect("a parent")).expect("dirs");
        std::fs::write(folder.join(path), text).expect("write");
    }

    imported(&home.import(&folder, "dl"));

    assert!(
        home.path("mlc01/usr/title/00050000/10101c00/code/Game.rpx")
            .is_file()
    );
    assert!(
        !folder.exists(),
        "the source is gone once the copy is whole"
    );
    assert_eq!(home.names("mlc01/usr/title/00050000"), ["10101c00"]);
}

#[test]
fn a_game_installed_before_without_an_entry_gets_its_entry() {
    let home = WiiuHome::new();
    home.installed_title(GAME, 32);
    let folder = home.folder_download("dl", GAME, 32, "G", true);

    let found = home.import(&folder, "dl");

    assert!(
        imported(&found).contains("was installed already"),
        "{found:?}"
    );
    assert_eq!(home.names("roms/wiiu"), ["G.wiiu"]);
    assert!(folder.exists(), "it is not moved: the pass trashes it");
}

#[test]
fn an_older_game_whose_newer_one_has_no_entry_gives_it_its_entry() {
    let home = WiiuHome::new();
    home.installed_title(GAME, 32);
    let folder = home.folder_download("dl", GAME, 16, "G", true);

    let found = home.import(&folder, "dl");

    assert!(
        imported(&found).contains("v32 was installed already"),
        "{found:?}"
    );
    assert_eq!(home.names("roms/wiiu"), ["G.wiiu"]);
    assert!(
        home.path("mlc01/usr/title/00050000/10101c00/code/old.rpx")
            .is_file(),
        "the newer one is kept"
    );
    assert!(folder.exists(), "it is not moved: the pass trashes it");

    let again = home.folder_download("again", GAME, 16, "G", true);
    let found = home.import(&again, "again");
    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)]
            if what.contains("v16 is older: v32 is installed") && what.contains("G.wiiu is its entry")),
        "{found:?}"
    );
    assert_eq!(home.names("roms/wiiu"), ["G.wiiu"]);
}

#[test]
fn a_staging_folder_a_killed_run_left_is_kept_when_a_newer_version_replaces_the_installed_one() {
    let home = WiiuHome::new();
    home.installed_title(UPDATE, 16);
    home.write(
        "mlc01/usr/title/0005000e/.10101c00.emukeep-new/code/left.rpx",
        "left",
    );
    let folder = home.folder_download("dl", UPDATE, 32, "G", true);

    let found = home.import(&folder, "dl");

    assert!(
        matches!(&found[0], Found::Imported(what) if what.contains("v32 replaced v16")),
        "{found:?}"
    );
    assert_eq!(
        home.read("mlc01/usr/title/0005000e/.10101c00.emukeep-new/code/left.rpx"),
        "left"
    );
    assert_eq!(
        home.read("mlc01/usr/title/0005000e/10101c00/code/Game.rpx"),
        "rpx"
    );
}

#[test]
fn a_game_that_cannot_be_given_its_entry_is_not_installed() {
    let home = WiiuHome::new();
    let folder = home.folder_download("dl", GAME, 32, "G", true);
    emukeep_testkit::close_folder(&home.path("roms/wiiu"));
    // A superuser writes anywhere: the entry cannot fail there.
    if rustix::process::geteuid().is_root() {
        return;
    }

    let found = home.import(&folder, "dl");

    emukeep_testkit::reopen_folder(&home.path("roms/wiiu"));
    assert!(failed(&found).contains("cannot be written"), "{found:?}");
    assert!(
        folder.join("code/Game.rpx").is_file(),
        "the folder is back whole"
    );
    assert!(
        !home.path("mlc01/usr").exists(),
        "nothing of it is left in the MLC"
    );
}

#[test]
fn an_interrupted_install_leaves_the_folder_where_it_was_and_nothing_in_the_mlc() {
    for after in 0..40 {
        let home = WiiuHome::new();
        let elsewhere = tempfile::tempdir_in("/dev/shm").expect("a folder in /dev/shm");
        let folder = elsewhere.path().join("dl");
        for (path, text) in [
            ("code/app.xml", emukeep_testkit::wiiu::app_xml(GAME, 32)),
            ("code/Game.rpx", "rpx".to_owned()),
            ("meta/meta.xml", emukeep_testkit::wiiu::meta_xml("Far Game")),
            ("content/a/b.bin", "b".to_owned()),
        ] {
            std::fs::create_dir_all(folder.join(path).parent().expect("a parent")).expect("dirs");
            std::fs::write(folder.join(path), text).expect("write");
        }
        let asked = std::cell::Cell::new(0);
        let interrupted = || {
            asked.set(asked.get() + 1);
            asked.get() > after
        };

        let found = emukeep_core::import::pass::Importer::import(
            &home.importer(),
            &folder,
            "dl",
            &interrupted,
        );

        if found == [Found::Interrupted] {
            assert!(
                folder.join("content/a/b.bin").is_file(),
                "after {after}: the source is whole"
            );
            assert!(
                !home.path("mlc01/usr").exists(),
                "after {after}: the MLC is as it was"
            );
            assert!(
                home.names("roms/wiiu").is_empty(),
                "after {after}: no entry"
            );
        } else {
            imported(&found);
            assert!(
                home.path("mlc01/usr/title/00050000/10101c00/content/a/b.bin")
                    .is_file()
            );
            return;
        }
    }
    panic!("an install asked more than 40 times");
}
