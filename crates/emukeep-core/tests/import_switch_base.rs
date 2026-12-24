//! Base games: told by a title id ending `000`, placed in ES-DE's `switch` folder, and already in
//! the library when the title id (or, with none, the name and size) is there.

mod support;

use emukeep_core::import::pass::{Found, Importer};
use emukeep_testkit::switch;
use support::switch::{SwitchHome, options};

const BASE: &str = "0100AAAA00000000";

fn imported(found: &[Found]) -> bool {
    matches!(found, [Found::Imported(_)])
}

#[test]
fn a_base_nsp_is_moved_into_es_des_switch_folder() {
    let home = SwitchHome::new();
    let path = home.download("Game [0100AAAA00000000][v0].nsp", &switch::nsp(None));

    let found = home.import(options(), &path);

    assert!(imported(&found), "{found:?}");
    assert_eq!(
        home.names("roms/switch"),
        ["Game [0100AAAA00000000][v0].nsp"]
    );
    assert!(!path.exists(), "it was moved");
    assert!(home.names("eden-content").is_empty());
}

#[test]
fn a_base_xci_with_no_title_id_is_a_base_game() {
    let home = SwitchHome::new();
    let path = home.download("Game.xci", &switch::xci_game(true));

    let found = home.import(options(), &path);

    assert!(imported(&found), "{found:?}");
    assert_eq!(home.names("roms/switch"), ["Game.xci"]);
}

#[test]
fn the_title_id_of_a_file_named_without_one_is_read_from_its_ticket() {
    let home = SwitchHome::new();
    home.write("roms/switch/Old name [0100AAAA00000000].nsp", "held");
    let path = home.download("Renamed.nsp", &switch::nsp(Some(BASE)));

    let found = home.import(options(), &path);

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert!(
        path.exists(),
        "the pass trashes the source, not the importer"
    );
}

#[test]
fn a_base_game_with_no_title_id_is_already_in_the_library_when_a_file_of_that_name_and_size_is() {
    let home = SwitchHome::new();
    let bytes = switch::nsp(None);
    home.write("roms/switch/Game.nsp", &String::from_utf8_lossy(&bytes));
    std::fs::write(home.path("roms/switch/Game.nsp"), &bytes).expect("write");
    let path = home.download("Game.nsp", &bytes);

    let found = home.import(options(), &path);

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("roms/switch"), ["Game.nsp"]);
}

#[test]
fn a_different_file_of_that_name_is_placed_with_a_number_added() {
    let home = SwitchHome::new();
    std::fs::write(home.path("roms/switch/Game.nsp"), b"something else").expect("write");
    let path = home.download("Game.nsp", &switch::nsp(None));

    let found = home.import(options(), &path);

    assert!(imported(&found), "{found:?}");
    assert_eq!(home.names("roms/switch"), ["Game (2).nsp", "Game.nsp"]);
    assert_eq!(
        std::fs::read(home.path("roms/switch/Game.nsp")).expect("read"),
        b"something else",
        "the file that was there is untouched"
    );
}

#[test]
fn a_same_sized_file_of_another_name_is_not_the_same_game() {
    let home = SwitchHome::new();
    let bytes = switch::nsp(None);
    std::fs::write(home.path("roms/switch/Other.nsp"), &bytes).expect("write");
    let path = home.download("Game.nsp", &bytes);

    let found = home.import(options(), &path);

    assert!(imported(&found), "{found:?}");
}

#[test]
fn a_truncated_nsp_fails_with_the_reason_and_stays_where_it_is() {
    let home = SwitchHome::new();
    let whole = switch::nsp(Some(BASE));
    let path = home.download("Cut [0100AAAA00000000].nsp", &whole[..whole.len() - 2]);

    let found = home.import(options(), &path);

    let [Found::Failed { path: at, reason }] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(at, &path);
    assert!(reason.contains("past the end of the file"), "{reason}");
    assert!(
        home.names("roms/switch").is_empty(),
        "nothing in the library"
    );
}

#[test]
fn a_base_game_fails_when_es_de_or_its_switch_folder_is_not_there() {
    let home = SwitchHome::new();
    let path = home.download("Game.nsp", &switch::nsp(None));
    std::fs::remove_dir(home.path("roms/switch")).expect("remove");

    let missing_folder = home.import(options(), &path);
    std::fs::remove_dir_all(home.path("ES-DE")).expect("remove ES-DE");
    let no_es_de = home.import(options(), &path);

    let reason = |found: &[Found]| match found {
        [Found::Failed { reason, .. }] => reason.clone(),
        other => panic!("{other:?}"),
    };
    assert!(
        reason(&missing_folder).contains("switch folder"),
        "{missing_folder:?}"
    );
    assert!(
        reason(&no_es_de).contains("ES-DE was not found"),
        "{no_es_de:?}"
    );
    assert!(path.exists());
}

#[test]
fn a_folder_of_downloads_hands_over_every_switch_file_in_it_and_nothing_else() {
    let home = SwitchHome::new();
    home.download("Set/One [0100AAAA00000000].nsp", &switch::nsp(None));
    home.download(
        "Set/sub/Two [0100BBBB00000000].xci",
        &switch::xci_game(true),
    );
    home.download("Set/readme.txt", b"hello");
    home.download(
        "Set/.hidden/Three [0100CCCC00000000].nsp",
        &switch::nsp(None),
    );

    let found = home
        .importer(options())
        .import(&home.path("Downloads/switch/Set"), "Set", &|| false);

    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        home.names("roms/switch"),
        ["One [0100AAAA00000000].nsp", "Two [0100BBBB00000000].xci"]
    );
    assert!(home.path("Downloads/switch/Set/readme.txt").exists());
}

#[test]
fn something_that_is_not_a_switch_file_is_not_found() {
    let home = SwitchHome::new();
    let path = home.download("notes.txt", b"hello");

    assert!(home.import(options(), &path).is_empty());
}

#[test]
fn an_interruption_between_files_stops_there() {
    let home = SwitchHome::new();
    home.download("Set/One [0100AAAA00000000].nsp", &switch::nsp(None));

    let found = home
        .importer(options())
        .import(&home.path("Downloads/switch/Set"), "Set", &|| true);

    assert_eq!(found, [Found::Interrupted]);
    assert!(home.names("roms/switch").is_empty());
}

#[test]
fn a_rom_folder_with_a_part_that_cannot_be_read_fails_the_game_rather_than_passing_it_over() {
    let home = SwitchHome::new();
    let locked = home.path("roms/switch/locked");
    std::fs::create_dir_all(&locked).expect("folder");
    home.write("roms/switch/locked/Game [0100AAAA00000000].nsp", "held");
    let path = home.download("Game [0100AAAA00000000][v0].nsp", &switch::nsp(None));
    emukeep_testkit::lock_folder(&locked);

    let found = home.import(options(), &path);

    emukeep_testkit::reopen_folder(&locked);
    match found.as_slice() {
        [Found::Failed { reason, .. }] => assert!(
            reason.contains("cannot be read") && reason.contains("locked"),
            "{reason}"
        ),
        other => panic!("{other:?}"),
    }
    assert!(path.exists(), "the source stays where it was");
}
