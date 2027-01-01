mod support;

use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use emukeep_core::import::pass::{Found, Importer};
use emukeep_testkit::ps4::{DLC, GAME, UPDATE, param_sfo, pkg};
use support::ps4::{Ps4Home, Tool};

const ID: &str = "CUSA03173";

fn elsewhere(home: &Ps4Home) -> tempfile::TempDir {
    let dir = tempfile::tempdir_in("/dev/shm").expect("a folder in /dev/shm");
    let device = |path: &Path| fs::metadata(path).expect("there").dev();
    assert_ne!(
        device(dir.path()),
        device(home.home()),
        "/dev/shm and the temporary folder must be two drives for a move to be a copy"
    );
    dir
}

fn interrupted_after(after: usize) -> impl Fn() -> bool {
    let asked = std::cell::Cell::new(0);
    move || {
        asked.set(asked.get() + 1);
        asked.get() > after
    }
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("dirs");
    fs::write(path, bytes).expect("write");
}

fn contents(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).expect("readable") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let bytes = fs::read(&path).expect("readable");
                found.push((path.strip_prefix(folder).expect("inside").to_owned(), bytes));
            }
        }
    }
    found.sort();
    found
}

fn game_at(at: &Path) {
    write(
        &at.join("sce_sys/param.sfo"),
        &param_sfo(
            ID,
            GAME,
            "Game",
            Some("EP9000-CUSA03173_00-GAME"),
            Some("01.00"),
        ),
    );
    write(&at.join("eboot.bin"), b"eboot");
    for piece in 0..5 {
        write(&at.join(format!("pieces/{piece}.bin")), &[piece; 4096]);
    }
}

fn nothing_in_es_de(home: &Ps4Home) {
    assert_eq!(home.names("roms/ps4"), Vec::<String>::new());
    assert!(
        !home.path("ES-DE/gamelists/ps4/gamelist.xml").exists(),
        "no game list was written"
    );
}

#[test]
fn a_game_stopped_while_copied_across_drives_is_left_whole_with_nothing_of_it_in_the_library() {
    let home = Ps4Home::new();
    let downloads = elsewhere(&home);
    let game = downloads.path().join("Game");
    game_at(&game);
    let before = contents(&game);

    let found = home
        .importer(home.options())
        .import(&game, "Game", &interrupted_after(1));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(contents(&game), before);
    assert_eq!(home.names("games"), Vec::<String>::new());
    nothing_in_es_de(&home);
}

#[test]
fn a_game_stopped_after_it_was_moved_goes_back_and_leaves_no_serial_file_or_entry() {
    let home = Ps4Home::new();
    let game = home.path("Downloads/ps4/Game");
    game_at(&game);
    let before = contents(&game);

    let found = home
        .importer(home.options())
        .import(&game, "Game", &interrupted_after(1));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(contents(&game), before);
    assert_eq!(home.names("games"), Vec::<String>::new());
    nothing_in_es_de(&home);
}

#[test]
fn a_game_whose_entry_cannot_be_written_goes_back_across_drives_whole() {
    let home = Ps4Home::new();
    let downloads = elsewhere(&home);
    let game = downloads.path().join("Game");
    game_at(&game);
    let before = contents(&game);
    home.write("ES-DE/gamelists/ps4/gamelist.xml", "not xml <<<");

    let found = home.import(home.options(), &game, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Failed { .. }]),
        "{found:?}"
    );
    assert_eq!(contents(&game), before);
    assert_eq!(home.names("games"), Vec::<String>::new());
    assert_eq!(home.names("roms/ps4"), Vec::<String>::new());
    assert_eq!(home.read("ES-DE/gamelists/ps4/gamelist.xml"), "not xml <<<");
}

#[test]
fn a_dlc_stopped_while_copied_leaves_no_folder_of_its_title_id_in_the_addon_dir() {
    let home = Ps4Home::new();
    let downloads = elsewhere(&home);
    let dlc = downloads.path().join("Jacket");
    write(
        &dlc.join("sce_sys/param.sfo"),
        &param_sfo(
            "CUSA00004",
            DLC,
            "Jacket",
            Some("EP9000-CUSA00004_00-JACKET"),
            None,
        ),
    );
    for piece in 0..5 {
        write(&dlc.join(format!("pieces/{piece}.bin")), &[piece; 4096]);
    }
    let before = contents(&dlc);

    let found = home
        .importer(home.options())
        .import(&dlc, "Jacket", &interrupted_after(1));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(contents(&dlc), before);
    assert_eq!(home.names("dlc"), Vec::<String>::new());
}

#[test]
fn a_newer_update_stopped_after_the_swap_puts_the_older_one_back_and_trashes_nothing() {
    let home = Ps4Home::new();
    home.installed_game(ID, "01.00");
    home.installed_update(ID, Some("01.09"));
    let update = home.path("Downloads/ps4/Patch");
    write(
        &update.join("sce_sys/param.sfo"),
        &param_sfo(ID, UPDATE, "Patch", None, Some("01.10")),
    );
    write(&update.join("eboot.bin"), b"new eboot");
    let before = contents(&update);
    let installed = contents(&home.path("games/CUSA03173-UPDATE"));

    let found = home
        .importer(home.options())
        .import(&update, "Patch", &interrupted_after(1));

    assert_eq!(
        found,
        [Found::Interrupted],
        "no Superseded: nothing is trashed"
    );
    assert_eq!(contents(&update), before);
    assert_eq!(contents(&home.path("games/CUSA03173-UPDATE")), installed);
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
}

#[test]
fn a_package_stopped_while_the_tool_runs_leaves_the_package_and_no_scratch_folder() {
    let home = Ps4Home::new();
    home.tool(&Tool::Hangs);
    let path = home.download("Game.pkg", &pkg(1000));
    let calls = home.path("fake/calls");

    let found = home
        .importer(home.options())
        .import(&path, "Game", &|| calls.exists());

    assert_eq!(found, [Found::Interrupted]);
    assert!(path.is_file());
    assert_eq!(home.names("Downloads/ps4"), ["Game.pkg"]);
    assert_eq!(home.names("games"), Vec::<String>::new());
    nothing_in_es_de(&home);
}

#[test]
fn a_package_stopped_while_its_game_is_copied_across_drives_leaves_nothing_but_the_package() {
    let home = Ps4Home::new();
    let downloads = elsewhere(&home);
    let files = [
        (
            "sce_sys/param.sfo",
            param_sfo(
                ID,
                GAME,
                "Game",
                Some("EP9000-CUSA03173_00-GAME"),
                Some("01.00"),
            ),
        ),
        ("eboot.bin", b"eboot".to_vec()),
        ("pieces/0.bin", vec![1; 4096]),
        ("pieces/1.bin", vec![2; 4096]),
    ];
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    home.tool(&Tool::Extracts {
        name: "Game",
        files: &refs,
    });
    let path = downloads.path().join("Game.pkg");
    fs::write(&path, pkg(1000)).expect("package");

    let found = home
        .importer(home.options())
        .import(&path, "Game", &|| !home.names("games").is_empty());

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(home.tool_calls().len(), 1);
    let names: Vec<String> = fs::read_dir(downloads.path())
        .expect("list")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["Game.pkg"], "the scratch folder is gone");
    assert_eq!(home.names("games"), Vec::<String>::new());
    nothing_in_es_de(&home);
}

#[test]
fn an_item_of_two_things_stopped_between_them_keeps_the_first_whole_and_leaves_the_second() {
    let home = Ps4Home::new();
    let item = home.path("Downloads/ps4/Pack");
    game_at(&item.join("A game"));
    write(
        &item.join("B jacket/sce_sys/param.sfo"),
        &param_sfo(
            "CUSA00004",
            DLC,
            "Jacket",
            Some("EP9000-CUSA00004_00-JACKET"),
            None,
        ),
    );

    let found = home
        .importer(home.options())
        .import(&item, "Pack", &interrupted_after(2));

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(matches!(&found[0], Found::Imported(_)), "{found:?}");
    assert_eq!(found[1], Found::Interrupted);
    assert!(home.path("games/CUSA03173/eboot.bin").is_file());
    assert_eq!(
        home.read("roms/ps4/Game.ps4"),
        ID,
        "a game of two things is named by its title"
    );
    assert!(item.join("B jacket/sce_sys/param.sfo").is_file());
    assert_eq!(home.names("dlc"), Vec::<String>::new());
}
