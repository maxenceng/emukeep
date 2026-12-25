//! Base games: a folder holding `sce_sys/param.sfo` (`CATEGORY gd`) and `eboot.bin` is moved into
//! the first enabled install dir and given a serial file and a game list entry that ES-DE starts
//! by serial; what is in the library already is not imported twice.

mod support;

use std::fs;
use std::os::unix::fs::symlink;

use emukeep_core::import::pass::Found;
use emukeep_testkit::ps4::{GAME, param_sfo};
use support::ps4::Ps4Home;

const ID: &str = "CUSA03173";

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
fn a_base_game_goes_to_its_title_id_in_the_install_dir_with_a_serial_file_and_an_entry() {
    let home = Ps4Home::new();
    let folder = home.game_download("Bloodborne", ID, "Bloodborne\u{2122}", "01.00");

    let found = home.import(home.options(), &folder, "Bloodborne");

    imported(&found);
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert!(home.path("games/CUSA03173/sce_sys/param.sfo").is_file());
    assert!(!folder.exists(), "it was moved");
    assert_eq!(home.read("roms/ps4/Bloodborne.ps4"), ID);
    let list = home.gamelist();
    assert!(list.contains("<path>./Bloodborne.ps4</path>"), "{list}");
    assert!(list.contains("<name>Bloodborne</name>"), "{list}");
    assert!(
        list.contains("<altemulator>shadPS4 Game Serial (Standalone)</altemulator>"),
        "{list}"
    );
}

#[test]
fn the_first_enabled_install_dir_is_the_one_a_game_goes_to() {
    let home = Ps4Home::new();
    std::fs::create_dir_all(home.path("second")).expect("dir");
    home.shadps4_config(
        &[("games", false), ("second", true), ("games", true)],
        Some("dlc"),
    );
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    imported(&home.import(home.options(), &folder, "Bloodborne"));

    assert!(home.path("second/CUSA03173/eboot.bin").is_file());
    assert!(!home.path("games/CUSA03173").exists());
}

#[test]
fn a_game_that_is_one_of_several_things_in_an_item_takes_its_title_from_its_param_sfo() {
    let home = Ps4Home::new();
    let both = home.path("Downloads/ps4/Pack");
    home.game_download("Pack/The Game", ID, "Real Title", "01.00");
    home.dlc_download("Pack/Dlc", ID, Some("EP9000-CUSA03173_00-LABELONE"));

    let found = home.import(home.options(), &both, "Pack");

    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(home.read("roms/ps4/Real Title.ps4"), ID);
}

#[test]
fn a_name_that_is_taken_gets_a_number_in_the_serial_file_and_the_entry() {
    let home = Ps4Home::new();
    home.write("roms/ps4/Bloodborne.ps4", "CUSA99999");
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    imported(&home.import(home.options(), &folder, "Bloodborne"));

    assert_eq!(home.read("roms/ps4/Bloodborne (2).ps4"), ID);
    assert_eq!(home.read("roms/ps4/Bloodborne.ps4"), "CUSA99999");
    assert!(
        home.gamelist()
            .contains("<path>./Bloodborne (2).ps4</path>")
    );
}

#[test]
fn a_game_installed_with_an_entry_is_already_in_the_library_and_nothing_is_touched() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.write("roms/ps4/Mine.ps4", ID);
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    let found = home.import(home.options(), &folder, "Bloodborne");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)] if what.contains("Mine.ps4")),
        "{found:?}"
    );
    assert!(folder.exists(), "the source is left for the pass to trash");
    assert_eq!(home.names("roms/ps4"), ["Mine.ps4"]);
    assert_eq!(home.gamelist(), "");
}

#[test]
fn a_game_installed_in_a_later_enabled_dir_counts_and_a_ps4_link_to_it_is_its_entry() {
    let home = Ps4Home::new();
    fs::create_dir_all(home.path("second")).expect("dir");
    home.shadps4_config(&[("games", true), ("second", true)], Some("dlc"));
    home.write_bytes(
        &format!("second/{ID}/sce_sys/param.sfo"),
        &param_sfo(ID, GAME, "Installed", None, Some("01.00")),
    );
    home.write(&format!("second/{ID}/eboot.bin"), "x");
    symlink(
        home.path(&format!("second/{ID}")),
        home.path("roms/ps4/Linked.ps4"),
    )
    .expect("link");
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    let found = home.import(home.options(), &folder, "Bloodborne");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)] if what.contains("Linked.ps4")),
        "{found:?}"
    );
    assert!(!home.path(&format!("games/{ID}")).exists());
}

#[test]
fn a_game_installed_with_no_entry_gets_only_the_entry() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    let found = home.import(home.options(), &folder, "Bloodborne");

    assert!(imported(&found).contains("installed already"), "{found:?}");
    assert_eq!(home.read("roms/ps4/Bloodborne.ps4"), ID);
    assert!(home.gamelist().contains("shadPS4 Game Serial"));
    assert_eq!(
        home.read(&format!("games/{ID}/eboot.bin")),
        "eboot",
        "the installed game is not replaced"
    );
}

#[test]
fn a_link_the_system_s_alternative_emulator_and_the_configs_are_never_changed() {
    let home = Ps4Home::new();
    home.installed_game("CUSA00001", "01.00");
    let link = home.path("roms/ps4/Old.ps4");
    symlink(home.path("games/CUSA00001"), &link).expect("link");
    let config = home.read(".local/share/shadPS4/config.json");
    home.write(
        "ES-DE/gamelists/ps4/gamelist.xml",
        "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>Mine</label>\n</alternativeEmulator>\n<gameList>\n</gameList>\n",
    );
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    imported(&home.import(home.options(), &folder, "Bloodborne"));

    assert!(home.gamelist().contains("<altemulator>shadPS4 Game Serial"));
    assert!(
        home.gamelist()
            .contains("<alternativeEmulator>\n\t<label>Mine</label>\n</alternativeEmulator>"),
        "{}",
        home.gamelist()
    );

    assert_eq!(
        fs::read_link(&link).expect("still a link"),
        home.path("games/CUSA00001")
    );
    assert_eq!(home.read(".local/share/shadPS4/config.json"), config);
    assert!(!home.path("ES-DE/custom_systems").exists());
}

#[test]
fn a_game_with_no_eboot_bin_fails_with_that_reason() {
    let home = Ps4Home::new();
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");
    fs::remove_file(folder.join("eboot.bin")).expect("remove");

    let found = home.import(home.options(), &folder, "Bloodborne");

    assert!(failed(&found).contains("no eboot.bin"), "{found:?}");
    assert!(folder.exists());
    assert!(home.names("games").is_empty());
}

#[test]
fn a_param_sfo_with_no_title_id_fails() {
    let home = Ps4Home::new();
    let folder = home.path("Downloads/ps4/Odd");
    home.write_bytes(
        "Downloads/ps4/Odd/sce_sys/param.sfo",
        &emukeep_testkit::ps3::sfo(&[("CATEGORY", emukeep_testkit::ps3::Sfo::Text("gd"))]),
    );

    let found = home.import(home.options(), &folder, "Odd");

    assert!(failed(&found).contains("no TITLE_ID"), "{found:?}");
}

#[test]
fn a_title_id_that_could_name_another_folder_fails() {
    let home = Ps4Home::new();
    let folder = home.path("Downloads/ps4/Odd");
    home.write_bytes(
        "Downloads/ps4/Odd/sce_sys/param.sfo",
        &param_sfo("../../x", GAME, "Odd", None, Some("01.00")),
    );
    home.write("Downloads/ps4/Odd/eboot.bin", "x");

    let found = home.import(home.options(), &folder, "Odd");

    assert!(failed(&found).contains("not a title id"), "{found:?}");
    assert!(home.names("games").is_empty());
}

#[test]
fn any_other_category_is_named_in_the_reason() {
    let home = Ps4Home::new();
    let folder = home.path("Downloads/ps4/Theme");
    home.write_bytes(
        "Downloads/ps4/Theme/sce_sys/param.sfo",
        &param_sfo(ID, "gdc", "Theme", None, Some("01.00")),
    );

    let found = home.import(home.options(), &folder, "Theme");

    assert!(failed(&found).contains("`gdc`"), "{found:?}");
}

#[test]
fn a_param_sfo_that_cannot_be_read_fails() {
    let home = Ps4Home::new();
    let folder = home.path("Downloads/ps4/Broken");
    home.write("Downloads/ps4/Broken/sce_sys/param.sfo", "not a psf at all");

    let found = home.import(home.options(), &folder, "Broken");

    assert!(
        failed(&found).contains("param.sfo cannot be read"),
        "{found:?}"
    );
}

#[test]
fn an_entry_that_cannot_be_written_puts_the_game_back() {
    let home = Ps4Home::new();
    // A custom system without the command: the list entry cannot be written.
    home.write(
        "ES-DE/custom_systems/es_systems.xml",
        "<systemList><system><name>ps4</name><fullname>PS4</fullname><path>%ROMPATH%/ps4</path><extension>.ps4</extension><command label=\"Mine\">/bin/true %ROM%</command><platform>ps4</platform><theme>ps4</theme></system></systemList>",
    );
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    let found = home.import(home.options(), &folder, "Bloodborne");

    assert!(failed(&found).contains("no command"), "{found:?}");
    assert!(
        folder.join("eboot.bin").is_file(),
        "the game is where it was"
    );
    assert!(home.names("games").is_empty());
    assert!(home.names("roms/ps4").is_empty(), "no serial file is left");
}
