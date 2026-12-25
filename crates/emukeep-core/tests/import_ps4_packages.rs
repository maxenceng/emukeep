//! `.pkg` packages: extracted by `ps4-pkg-tool <package> <scratch>` into a scratch folder beside the
//! package, judged on disk (exactly one folder holding `sce_sys/param.sfo` is left, whatever the
//! tool said), and the folder placed as an extracted one is.

mod support;

use std::path::Path;

use emukeep_core::import::pass::Found;
use emukeep_testkit::ps4::{DLC, GAME, UPDATE, param_sfo, pkg, ps3_pkg};
use support::ps4::{Ps4Home, Tool, no_tool};

const ID: &str = "CUSA03173";

fn game_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "sce_sys/param.sfo",
            param_sfo(
                ID,
                GAME,
                "Package Game",
                Some("EP9000-CUSA03173_00-GAME"),
                Some("01.00"),
            ),
        ),
        ("eboot.bin", b"eboot".to_vec()),
    ]
}

/// The tool extracts the folder `name` holding `files`.
fn extracts(home: &Ps4Home, name: &str, files: &[(&str, Vec<u8>)]) {
    let borrowed: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    home.tool(&Tool::Extracts {
        name,
        files: &borrowed,
    });
}

fn failed(found: &[Found]) -> &str {
    match found {
        [Found::Failed { reason, .. }] => reason,
        other => panic!("not one failure: {other:?}"),
    }
}

/// Nothing of the import left in the watch folder but what was put there.
fn no_scratch(home: &Ps4Home) {
    let left: Vec<String> = home
        .names("Downloads/ps4")
        .into_iter()
        .filter(|name| name.starts_with('.'))
        .collect();
    assert!(left.is_empty(), "scratch left: {left:?}");
}

/// What a package of 1000 bytes needs: 1.1 times that and a gibibyte.
const NEEDED: u64 = 1100 + (1 << 30);

fn exactly_enough(_: &Path) -> Result<u64, String> {
    Ok(NEEDED)
}

fn one_byte_short(_: &Path) -> Result<u64, String> {
    Ok(NEEDED - 1)
}

fn unreadable(_: &Path) -> Result<u64, String> {
    Err("the filesystem says nothing".to_owned())
}

#[test]
fn a_package_is_extracted_into_a_scratch_folder_beside_it_and_its_game_placed() {
    let home = Ps4Home::new();
    extracts(&home, "Package Game", &game_files());
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    let calls = home.tool_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let (given, scratch) = calls[0].split_once(' ').expect("two arguments");
    assert_eq!(given, path.display().to_string());
    assert!(
        scratch.starts_with(&format!(
            "{}/.emukeep-import-",
            home.path("Downloads/ps4").display()
        )),
        "{scratch}"
    );
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert_eq!(home.read("roms/ps4/Game.ps4"), ID);
    assert!(path.exists(), "the package is left for the pass to trash");
    no_scratch(&home);
}

#[test]
fn an_update_package_and_a_dlc_package_are_placed_by_their_param_sfo() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    let update = param_sfo(ID, UPDATE, "U", None, Some("01.09"));
    extracts(
        &home,
        "x",
        &[("sce_sys/param.sfo", update), ("eboot.bin", b"u".to_vec())],
    );
    let path = home.download("Patch.pkg", &pkg(1000));
    let found = home.import(home.options(), &path, "Patch");
    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());

    let dlc = param_sfo(ID, DLC, "D", Some("EP9000-CUSA03173_00-JACKET"), None);
    extracts(&home, "y", &[("sce_sys/param.sfo", dlc)]);
    let path = home.download("Dlc.pkg", &pkg(1000));
    let found = home.import(home.options(), &path, "Dlc");
    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert!(
        home.path("dlc/CUSA03173/JACKET/sce_sys/param.sfo")
            .is_file()
    );
    no_scratch(&home);
}

#[test]
fn a_game_package_is_handled_before_an_update_package_whatever_the_names() {
    let home = Ps4Home::new();
    let update = param_sfo(ID, UPDATE, "U", None, Some("01.09"));
    let game = game_files();
    let game_refs: Vec<(&str, &[u8])> = game.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let update_files: [(&str, &[u8]); 2] = [("sce_sys/param.sfo", &update), ("eboot.bin", b"u")];
    home.tool(&Tool::PerPackage(&[
        ("A update.pkg", "Patch", &update_files),
        ("B game.pkg", "Game", &game_refs),
    ]));
    home.download("Pack/A update.pkg", &pkg(1000));
    home.download("Pack/B game.pkg", &pkg(1000));

    let found = home.import(home.options(), &home.path("Downloads/ps4/Pack"), "Pack");

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        matches!(&found[0], Found::Imported(what) if what.contains("(CUSA03173) installed")),
        "the game is first: {found:?}"
    );
    assert!(
        matches!(&found[1], Found::Imported(what) if what.starts_with("update 01.09") && !what.contains("not installed")),
        "the update found its game: {found:?}"
    );
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert!(home.path("games/CUSA03173-UPDATE/eboot.bin").is_file());
    no_scratch(&home);
}

#[test]
fn a_game_in_a_package_already_in_the_library_is_skipped_and_the_scratch_goes() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.write("roms/ps4/Mine.ps4", ID);
    extracts(&home, "Package Game", &game_files());
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    no_scratch(&home);
}

#[test]
fn free_space_of_exactly_1_1_times_the_package_and_a_gibibyte_is_enough() {
    let home = Ps4Home::new();
    extracts(&home, "Package Game", &game_files());
    let path = home.download("Game.pkg", &pkg(1000));
    let mut options = home.options();
    options.free_space = exactly_enough;

    let found = home.import(options, &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
}

#[test]
fn one_byte_less_than_that_fails_the_package_with_the_reason_before_the_tool_runs() {
    let home = Ps4Home::new();
    extracts(&home, "Package Game", &game_files());
    let path = home.download("Game.pkg", &pkg(1000));
    let mut options = home.options();
    options.free_space = one_byte_short;

    let found = home.import(options, &path, "Game");

    let why = failed(&found);
    assert!(why.contains("not enough free space"), "{why}");
    assert!(why.contains(&NEEDED.to_string()), "{why}");
    assert!(home.tool_calls().is_empty());
    assert!(home.names("games").is_empty());
    no_scratch(&home);
}

#[test]
fn free_space_that_cannot_be_read_fails_the_package_without_running_the_tool() {
    let home = Ps4Home::new();
    let path = home.download("Game.pkg", &pkg(1000));
    let mut options = home.options();
    options.free_space = unreadable;

    let found = home.import(options, &path, "Game");

    assert!(failed(&found).contains("free space"), "{found:?}");
    assert!(home.tool_calls().is_empty());
}

#[test]
fn a_ps3_package_fails_as_one_and_any_other_file_as_not_a_ps4_package() {
    let home = Ps4Home::new();
    let ps3 = home.download("Ps3.pkg", &ps3_pkg());
    let other = home.download("Other.pkg", b"PK\x03\x04 a zip");
    let empty = home.download("Empty.pkg", b"");
    let short = home.download("Short.pkg", b"\x7FCN");

    assert_eq!(
        failed(&home.import(home.options(), &ps3, "Ps3")),
        "this is a PS3 package, not PS4"
    );
    for path in [&other, &empty, &short] {
        let found = home.import(home.options(), path, "x");
        assert!(failed(&found).starts_with("not a PS4 package"), "{found:?}");
    }
    assert!(home.tool_calls().is_empty());
}

#[test]
fn a_missing_tool_fails_the_package_naming_it_and_giving_no_link() {
    let home = Ps4Home::new();
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(no_tool(), &path, "Game");

    let why = failed(&found);
    assert!(why.contains("ps4-pkg-tool"), "{why}");
    assert!(!why.contains("http"), "{why}");
    no_scratch(&home);
}

#[test]
fn extracted_folders_still_import_without_the_tool() {
    let home = Ps4Home::new();
    let folder = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");

    let found = home.import(no_tool(), &folder, "Bloodborne");

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
}

#[test]
fn a_file_the_tool_cannot_open_exits_1_printing_an_empty_failed_to_open_line() {
    let home = Ps4Home::new();
    home.tool(&Tool::Exits {
        code: 1,
        says: "Failed to open PKG:",
    });
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert_eq!(failed(&found), "Failed to open PKG:");
    no_scratch(&home);
}

#[test]
fn a_tool_that_exits_with_nothing_to_say_fails_with_its_exit_code() {
    let home = Ps4Home::new();
    home.tool(&Tool::Exits { code: 7, says: "" });
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert_eq!(failed(&found), "ps4-pkg-tool exited with 7");
}

#[test]
fn a_truncated_package_that_exits_0_and_leaves_a_folder_of_spaces_fails_with_the_last_line() {
    let home = Ps4Home::new();
    extracts(&home, "   ", &[("junk.bin", b"x".to_vec())]);
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    let why = failed(&found);
    assert!(why.contains("Extraction complete"), "{why}");
    assert!(why.contains("0 folders"), "{why}");
    assert!(home.names("games").is_empty());
    no_scratch(&home);
}

#[test]
fn two_folders_holding_a_param_sfo_are_not_one_extraction() {
    let home = Ps4Home::new();
    let files = game_files();
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    home.tool(&Tool::PerPackage(&[("Game.pkg", "One", &refs)]));
    // A second folder is staged beside the first.
    home.write_bytes("fake/stage/Game.pkg/Two/sce_sys/param.sfo", &files[0].1);
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert!(failed(&found).contains("2 folders"), "{found:?}");
    assert!(home.names("games").is_empty());
    no_scratch(&home);
}

#[test]
fn the_folder_is_found_whatever_the_depth_the_tool_put_it_at() {
    let home = Ps4Home::new();
    let files = game_files();
    let nested: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(p, b)| (format!("inner/{p}"), b.clone()))
        .collect();
    let refs: Vec<(&str, &[u8])> = nested
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    home.tool(&Tool::Extracts {
        name: "Outer",
        files: &refs,
    });
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
}

#[test]
fn an_extraction_the_tool_reports_as_failed_is_not_imported_even_with_a_folder_on_disk() {
    let home = Ps4Home::new();
    // The tool extracted a whole-looking folder, then exited 3.
    let files = game_files();
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    home.tool(&Tool::Extracts {
        name: "Package Game",
        files: &refs,
    });
    let plan = format!("{}exit 3\n", home.read("fake/plan").replace("exit 0\n", ""));
    home.write("fake/plan", &plan);
    let path = home.download("Game.pkg", &pkg(1000));

    let found = home.import(home.options(), &path, "Game");

    assert_eq!(failed(&found), "Extraction complete");
    assert!(home.names("games").is_empty());
    no_scratch(&home);
}
