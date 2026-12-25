//! A Wii U title judged against every storage Cemu reads, the MLC and each game path, since Cemu
//! uses the highest version it finds in any of them: one that is not newer than a copy elsewhere is
//! already in the library, and a newer one goes where it belongs and leaves the other alone.

mod support;

use emukeep_core::import::pass::Found;
use emukeep_testkit::wiiu::{app_xml, tmd};
use support::wiiu::{GAME, UPDATE, WiiuHome};

fn imported(found: &[Found]) -> &str {
    match found {
        [Found::Imported(what)] => what,
        other => panic!("not one import: {other:?}"),
    }
}

fn already(found: &[Found]) -> &str {
    match found {
        [Found::AlreadyInLibrary(what)] => what,
        other => panic!("not one already in the library: {other:?}"),
    }
}

#[test]
fn a_dump_older_than_the_title_in_the_mlc_is_already_in_the_library_and_not_moved() {
    let home = WiiuHome::new();
    home.installed_title(UPDATE, 32);
    let dump = home.dump_download("dl", UPDATE, 16, true);

    let found = home.import(&dump, "dl");

    let what = already(&found);
    assert!(what.contains("v16 is older: v32 is installed in"), "{what}");
    assert!(what.contains("mlc01"), "{what}");
    assert!(home.names("wiiu-games").is_empty());
    assert!(dump.exists(), "the pass trashes it, not the importer");
}

#[test]
fn a_dump_already_in_another_game_path_is_not_copied_into_the_first() {
    let home = WiiuHome::new();
    home.cemu_settings(Some("mlc01"), &["wiiu-games", "more-games"]);
    home.write_bytes("more-games/Kept/title.tmd", &tmd(UPDATE, 32, 2));
    home.write("more-games/Kept/00000000.app", "kept");
    let dump = home.dump_download("dl", UPDATE, 32, true);

    let found = home.import(&dump, "dl");

    let what = already(&found);
    assert!(what.contains("v32 is installed already in"), "{what}");
    assert!(what.contains("more-games"), "{what}");
    assert!(home.names("wiiu-games").is_empty());
}

#[test]
fn a_folder_whose_game_is_a_dump_in_a_game_path_is_not_installed_and_only_gets_its_entry() {
    let home = WiiuHome::new();
    home.installed_dump("Kept", GAME, 32);
    let folder = home.folder_download("dl", GAME, 32, "G", true);

    let found = home.import(&folder, "dl");

    let what = imported(&found);
    assert!(what.contains("v32 was installed already in"), "{what}");
    assert!(what.contains("G.wiiu"), "{what}");
    assert!(!home.path("mlc01/usr/title").exists(), "nothing in the MLC");
    assert_eq!(home.names("roms/wiiu"), ["G.wiiu"]);
    assert!(folder.exists(), "the pass trashes it, not the importer");
}

#[test]
fn a_newer_folder_goes_into_the_mlc_and_leaves_an_older_dump_in_its_game_path() {
    let home = WiiuHome::new();
    home.installed_dump("Kept", UPDATE, 16);
    let folder = home.folder_download("dl", UPDATE, 32, "G", true);

    let found = home.import(&folder, "dl");

    assert!(imported(&found).contains("installed in"), "{found:?}");
    assert_eq!(
        home.read("mlc01/usr/title/0005000e/10101c00/code/Game.rpx"),
        "rpx"
    );
    assert_eq!(home.read("wiiu-games/Kept/00000000.app"), "old dump");
}

#[test]
fn a_newer_dump_never_replaces_a_decrypted_title_of_an_mlc_inside_its_game_path() {
    // EmuDeck's shape: the MLC is `roms/wiiu/mlc01`, and `roms/wiiu` is a game path.
    let home = WiiuHome::new();
    home.cemu_settings(Some("roms/wiiu/mlc01"), &["roms/wiiu"]);
    let title = "roms/wiiu/mlc01/usr/title/0005000e/10101c00";
    home.write(&format!("{title}/code/app.xml"), &app_xml(UPDATE, 16));
    home.write(&format!("{title}/code/old.rpx"), "old");
    let dump = home.dump_download("dl", UPDATE, 32, true);

    let found = home.import(&dump, "dl");

    assert!(imported(&found).contains("installed in"), "{found:?}");
    assert_eq!(home.read(&format!("{title}/code/old.rpx")), "old");
    assert!(home.path("roms/wiiu/dl/title.tmd").is_file());
}
