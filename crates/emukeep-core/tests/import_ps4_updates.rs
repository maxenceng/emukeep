//! Updates and DLC: an update goes beside its game as `<TITLE_ID>-UPDATE`, the newer replacing the
//! older (which goes to the Trash), and DLC goes to the addon dir as `<TITLE_ID>/<label>`.

mod support;

use std::fs;

use emukeep_core::import::pass::Found;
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

fn version_of(home: &Ps4Home, relative: &str) -> String {
    let bytes = fs::read(home.path(relative)).expect("a param.sfo");
    let text = String::from_utf8_lossy(&bytes);
    let at = text.find("01.").expect("a version");
    text[at..at + 5].to_owned()
}

#[test]
fn an_update_goes_beside_its_game() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    let folder = home.update_download("Patch", ID, "Bloodborne", "01.09");

    let found = home.import(home.options(), &folder, "Patch");

    assert!(!imported(&found).contains("not installed"), "{found:?}");
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
    assert_eq!(
        version_of(&home, "games/CUSA03173-UPDATE/sce_sys/param.sfo"),
        "01.09"
    );
    assert!(home.names("roms/ps4").is_empty(), "an update gets no entry");
}

#[test]
fn an_update_goes_to_the_enabled_dir_that_holds_its_game() {
    let home = Ps4Home::new();
    fs::create_dir_all(home.path("second")).expect("dir");
    home.shadps4_config(&[("games", true), ("second", true)], Some("dlc"));
    home.write_bytes(
        &format!("second/{ID}/sce_sys/param.sfo"),
        &emukeep_testkit::ps4::param_sfo(ID, "gd", "G", None, Some("01.00")),
    );
    let folder = home.update_download("Patch", ID, "Bloodborne", "01.09");

    imported(&home.import(home.options(), &folder, "Patch"));

    assert!(home.path("second/CUSA03173-UPDATE/eboot.bin").is_file());
    assert!(!home.path("games/CUSA03173-UPDATE").exists());
}

#[test]
fn an_update_whose_game_is_not_installed_goes_to_the_first_enabled_dir_and_says_so() {
    let home = Ps4Home::new();
    let folder = home.update_download("Patch", ID, "Bloodborne", "01.09");

    let found = home.import(home.options(), &folder, "Patch");

    let what = imported(&found);
    assert!(
        what.contains("its game CUSA03173 is not installed"),
        "{what}"
    );
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
}

#[test]
fn a_game_is_handled_before_its_update_whatever_the_names() {
    let home = Ps4Home::new();
    let item = home.path("Downloads/ps4/Pack");
    home.update_download("Pack/A first", ID, "Bloodborne", "01.09");
    home.game_download("Pack/Z last", ID, "Bloodborne", "01.00");

    let found = home.import(home.options(), &item, "Pack");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        matches!(&found[0], Found::Imported(what) if what.starts_with("Bloodborne (CUSA03173) installed")),
        "the game is first: {found:?}"
    );
    assert!(
        matches!(&found[1], Found::Imported(what) if what.starts_with("update 01.09 of CUSA03173 placed") && !what.contains("not installed")),
        "the update found its game: {found:?}"
    );
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
}

#[test]
fn a_newer_update_replaces_the_installed_one_which_goes_to_the_trash() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, Some("01.09"));
    let folder = home.update_download("Patch", ID, "Bloodborne", "01.10");

    let found = home.import(home.options(), &folder, "Patch");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(matches!(&found[0], Found::Imported(what) if what.contains("replaced 01.09")));
    let Found::Superseded { path, .. } = &found[1] else {
        panic!("the old one is superseded: {found:?}");
    };
    assert_eq!(
        version_of(&home, "games/CUSA03173-UPDATE/sce_sys/param.sfo"),
        "01.10"
    );
    assert_eq!(
        fs::read_to_string(home.path("games/CUSA03173-UPDATE/eboot.bin")).expect("eboot"),
        "eboot"
    );
    assert_eq!(
        fs::read_to_string(path.join("eboot.bin")).expect("the old one is whole"),
        "old eboot"
    );
    assert_eq!(path.parent().expect("a parent"), home.path("games"));
    assert_eq!(
        home.names("games"),
        [
            "CUSA03173",
            "CUSA03173-UPDATE",
            "CUSA03173-UPDATE (replaced 01.09)"
        ]
    );
}

#[test]
fn versions_are_compared_part_by_part_so_01_10_is_newer_than_01_09_and_01_09_is_not_newer() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, Some("01.10"));
    let older = home.update_download("Patch", ID, "Bloodborne", "01.09");

    let found = home.import(home.options(), &older, "Patch");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)] if what.contains("01.10")),
        "{found:?}"
    );
    assert_eq!(
        version_of(&home, "games/CUSA03173-UPDATE/sce_sys/param.sfo"),
        "01.10"
    );
}

#[test]
fn the_same_version_is_already_in_the_library() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, Some("01.09"));
    let same = home.update_download("Patch", ID, "Bloodborne", "1.9");

    let found = home.import(home.options(), &same, "Patch");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
}

#[test]
fn an_installed_version_that_cannot_be_read_keeps_the_installed_update_and_fails_the_new_one() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, None);
    let folder = home.update_download("Patch", ID, "Bloodborne", "01.10");

    let found = home.import(home.options(), &folder, "Patch");

    let why = failed(&found);
    assert!(
        why.contains("installed update") && why.contains("APP_VER"),
        "{why}"
    );
    assert!(why.contains("kept"), "{why}");
    assert_eq!(
        fs::read_to_string(home.path("games/CUSA03173-UPDATE/eboot.bin")).expect("eboot"),
        "old eboot"
    );
    assert!(folder.exists());
}

#[test]
fn an_incoming_version_that_cannot_be_read_fails_the_new_update_too() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, Some("01.09"));
    let folder = home.update_download("Patch", ID, "Bloodborne", "latest");

    let found = home.import(home.options(), &folder, "Patch");

    let why = failed(&found);
    assert!(
        why.contains("not a version") && why.contains("kept"),
        "{why}"
    );
    assert_eq!(
        version_of(&home, "games/CUSA03173-UPDATE/sce_sys/param.sfo"),
        "01.09"
    );
}

#[test]
fn a_dlc_goes_to_the_addon_dir_under_its_title_id_and_the_label_of_its_content_id() {
    let home = Ps4Home::new();
    let folder = home.dlc_download(
        "Jacket",
        "CUSA00004",
        Some("EP9000-CUSA00004_00-UNLOCKCOLEJACKET"),
    );

    let found = home.import(home.options(), &folder, "Jacket");

    imported(&found);
    assert!(
        home.path("dlc/CUSA00004/UNLOCKCOLEJACKET/sce_sys/param.sfo")
            .is_file()
    );
    assert!(home.names("roms/ps4").is_empty());
}

#[test]
fn a_content_id_of_exactly_twenty_characters_has_no_label_so_the_folder_s_name_is_used() {
    let home = Ps4Home::new();
    let twenty = "EP9000-CUSA00004_00-";
    assert_eq!(twenty.len(), 20);
    let folder = home.dlc_download("Jacket Folder", "CUSA00004", Some(twenty));

    imported(&home.import(home.options(), &folder, "Jacket"));

    assert!(
        home.path("dlc/CUSA00004/Jacket Folder/sce_sys/param.sfo")
            .is_file()
    );
}

#[test]
fn a_content_id_one_character_past_twenty_gives_a_label_of_that_character() {
    let home = Ps4Home::new();
    let folder = home.dlc_download("Jacket", "CUSA00004", Some("EP9000-CUSA00004_00-X"));

    imported(&home.import(home.options(), &folder, "Jacket"));

    assert!(home.path("dlc/CUSA00004/X/sce_sys/param.sfo").is_file());
}

#[test]
fn a_dlc_with_no_content_id_takes_the_folder_s_name() {
    let home = Ps4Home::new();
    let folder = home.dlc_download("Pack One", "CUSA00004", None);

    imported(&home.import(home.options(), &folder, "Pack"));

    assert!(home.path("dlc/CUSA00004/Pack One").is_dir());
}

#[test]
fn a_dlc_whose_title_id_and_label_exist_is_already_in_the_library() {
    let home = Ps4Home::new();
    home.write("dlc/CUSA00004/LABEL/sce_sys/param.sfo", "kept");
    let folder = home.dlc_download("Jacket", "CUSA00004", Some("EP9000-CUSA00004_00-LABEL"));

    let found = home.import(home.options(), &folder, "Jacket");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert_eq!(home.read("dlc/CUSA00004/LABEL/sce_sys/param.sfo"), "kept");
}

#[test]
fn a_second_dlc_of_the_same_game_joins_the_first() {
    let home = Ps4Home::new();
    home.write("dlc/CUSA00004/ONE/sce_sys/param.sfo", "one");
    let folder = home.dlc_download("Two", "CUSA00004", Some("EP9000-CUSA00004_00-TWO"));

    imported(&home.import(home.options(), &folder, "Two"));

    assert_eq!(home.names("dlc/CUSA00004"), ["ONE", "TWO"]);
}
