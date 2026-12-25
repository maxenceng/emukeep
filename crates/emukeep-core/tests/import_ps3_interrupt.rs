//! Ctrl-C and SIGTERM during a PS3 import, at each point the importer can be stopped: each thing an
//! item holds is either fully imported (installed or placed, its serial file and entry written) or
//! left as it was, with nothing of it in RPCS3's drive, ES-DE's folder or its game list.
//!
//! A move on one drive is a rename, which cannot be stopped halfway; a move across drives (the
//! downloads on the internal drive, the library on an SD card) is a copy, looked at between pieces.
//! The items of those tests sit in `/dev/shm`, a drive of its own, while the home is in the
//! system's temporary folder.

mod support;

use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use emukeep_core::import::pass::{Found, Importer};
use emukeep_testkit::ps3::{GAME_EXEC, disc_iso, eboot, game_sfo, pkg};
use support::ps3::{Install, Ps3Home, options};

const ID: &str = "UP0001-NPUB30133_00-0000000000000001";

/// A folder on another drive than `home`'s.
fn elsewhere(home: &Ps3Home) -> tempfile::TempDir {
    let dir = tempfile::tempdir_in("/dev/shm").expect("a folder in /dev/shm");
    let device = |path: &Path| fs::metadata(path).expect("there").dev();
    assert_ne!(
        device(dir.path()),
        device(home.home()),
        "/dev/shm and the temporary folder must be two drives for a move to be a copy"
    );
    dir
}

/// Interrupted from the `after`th time it is asked on: the importer asks once before each thing
/// it imports, and a copy asks before each piece.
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

/// Every file under `folder` with its bytes, by its path inside it.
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

/// Nothing of the import in ES-DE: no entry in its `ps3` folder, hidden or not, and no game list.
fn nothing_in_es_de(home: &Ps3Home) {
    assert_eq!(home.names("roms/ps3"), Vec::<String>::new());
    assert!(
        !home.path("ES-DE/gamelists/ps3/gamelist.xml").exists(),
        "no game list was written"
    );
}

#[test]
fn a_game_laid_out_as_on_the_drive_stopped_while_copied_into_rpcs3_is_left_whole() {
    let home = Ps3Home::new();
    let downloads = elsewhere(&home);
    let game = downloads.path().join("NPUB30133");
    write(
        &game.join("PARAM.SFO"),
        &game_sfo("NPUB30133", "Drive Game", "HG", "01.00"),
    );
    write(&game.join("USRDIR/EBOOT.BIN"), &eboot(true));
    let before = contents(&game);

    let found = home
        .importer(options())
        .import(&game, "Drive Game", &interrupted_after(1));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(contents(&game), before);
    assert_eq!(home.names("hdd0/game"), Vec::<String>::new());
    nothing_in_es_de(&home);
}

#[test]
fn a_disc_folder_stopped_while_copied_into_es_de_is_left_whole() {
    let home = Ps3Home::new();
    let downloads = elsewhere(&home);
    let disc = downloads.path().join("Disc Game");
    write(
        &disc.join("PS3_GAME/PARAM.SFO"),
        &game_sfo("BLUS30001", "Disc Game", "DG", "01.00"),
    );
    write(&disc.join("PS3_GAME/USRDIR/EBOOT.BIN"), &eboot(true));
    write(&disc.join("PS3_DISC.SFB"), b".SFB");
    let before = contents(&disc);

    let found = home
        .importer(options())
        .import(&disc, "Disc Game", &interrupted_after(1));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(contents(&disc), before);
    nothing_in_es_de(&home);
}

#[test]
fn an_encrypted_image_stopped_while_copied_into_es_de_takes_its_key_back() {
    // RPCS3 0.0.42 boots encrypted images: the key is placed first, then the image is copied.
    let home = Ps3Home::new();
    let downloads = elsewhere(&home);
    let image = downloads.path().join("Disc.iso");
    let key = downloads.path().join("Disc.dkey");
    let image_bytes = disc_iso("BLUS30001", "Disc Game", false);
    write(&image, &image_bytes);
    write(&key, &[1u8; 16]);

    let found = home
        .importer(options())
        .import(&image, "Disc", &interrupted_after(1));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(fs::read(&image).expect("the image"), image_bytes);
    assert_eq!(fs::read(&key).expect("the key"), [1u8; 16]);
    nothing_in_es_de(&home);
}

#[test]
fn an_image_stopped_while_7z_extracts_it_is_left_and_the_scratch_goes() {
    let home = Ps3Home::new();
    home.rpcs3_version("RPCS3 0.0.38-18000-abcdef12 Alpha");
    let seven = home.path("fake/7z-hangs");
    emukeep_testkit::write_executable(&seven, "#!/bin/sh\nexec /bin/sleep 600\n");
    let image_bytes = disc_iso("BLUS30001", "Disc Game", true);
    let image = home.download("Disc.iso", &image_bytes);
    let mut options = options();
    options.seven_zip = Some(seven);

    let found = home
        .importer(options)
        .import(&image, "Disc", &interrupted_after(3));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(fs::read(&image).expect("the image"), image_bytes);
    assert_eq!(
        home.names("Downloads/ps3"),
        ["Disc.iso"],
        "no scratch is left"
    );
    nothing_in_es_de(&home);
}

#[test]
fn a_package_stopped_while_rpcs3_installs_it_takes_back_the_licence_and_edat_it_copied() {
    let home = Ps3Home::new();
    home.install(&Install::Hangs);
    let folder = home.path("Downloads/ps3/Game");
    home.write_bytes(
        "Downloads/ps3/Game/Game.pkg",
        &pkg(ID, Some(GAME_EXEC), false),
    );
    home.write_bytes(&format!("Downloads/ps3/Game/{ID}.rap"), &[7u8; 16]);
    home.write_bytes("Downloads/ps3/Game/Game.edat", b"edat");
    let before = contents(&folder);

    let found = home
        .importer(options())
        .import(&folder, "Game", &interrupted_after(3));

    assert_eq!(found, [Found::Interrupted]);
    assert_eq!(home.rpcs3_calls().len(), 1, "RPCS3 was started");
    assert_eq!(contents(&folder), before);
    assert_eq!(
        home.names("hdd0/home/00000001/exdata"),
        Vec::<String>::new()
    );
    assert_eq!(home.names("hdd0/game"), Vec::<String>::new());
    nothing_in_es_de(&home);
}

#[test]
fn an_item_of_two_games_stopped_between_them_has_the_first_fully_imported_and_the_second_untouched()
{
    let home = Ps3Home::new();
    let tree = home.path("Downloads/ps3/Pack");
    for (id, title) in [("NPUB30133", "First Game"), ("NPUB30134", "Second Game")] {
        home.write_bytes(
            &format!("Downloads/ps3/Pack/{id}/PARAM.SFO"),
            &game_sfo(id, title, "HG", "01.00"),
        );
        home.write_bytes(
            &format!("Downloads/ps3/Pack/{id}/USRDIR/EBOOT.BIN"),
            &eboot(true),
        );
    }
    let second = contents(&tree.join("NPUB30134"));

    let found = home
        .importer(options())
        .import(&tree, "Pack", &interrupted_after(1));

    match found.as_slice() {
        [Found::Imported(_), Found::Interrupted] => {}
        other => panic!("not one import then an interruption: {other:?}"),
    }
    assert_eq!(home.names("hdd0/game"), ["NPUB30133"]);
    assert_eq!(home.names("roms/ps3"), ["First Game.ps3"]);
    assert_eq!(home.read("roms/ps3/First Game.ps3"), "NPUB30133");
    assert!(
        home.gamelist().contains("First Game"),
        "{}",
        home.gamelist()
    );
    assert!(!home.gamelist().contains("Second Game"));
    assert_eq!(contents(&tree.join("NPUB30134")), second);
}
