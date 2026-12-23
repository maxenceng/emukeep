//! The native id of the game a launch starts, read cheaply from the ROM's name, its contents or
//! the arguments: Switch and Wii U title ids and Dolphin's Game ID. Fixture files in a temp dir.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{
    Adapter, CemuAdapter, DolphinAdapter, EdenAdapter, Host, RyubingAdapter,
};

fn host() -> Host {
    Host::at(Path::new("/path/to/home"))
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

fn rom(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(name))
}

#[test]
fn eden_reads_the_base_title_id_from_the_rom_name_in_upper_case() {
    let eden = EdenAdapter::new("eden", host());

    let found = eden.launched_game(
        rom("/roms/Zelda [01007ef00011e000][v0].nsp").as_deref(),
        &[],
    );

    assert_eq!(
        found.expect("readable"),
        Some("01007EF00011E000".to_owned())
    );
}

#[test]
fn eden_reads_it_from_the_arguments_when_the_rom_name_has_none() {
    let eden = EdenAdapter::new("eden", host());

    let found = eden.launched_game(None, &args(&["-g", "-f", "/roms/01007EF00011E000.xci"]));

    assert_eq!(
        found.expect("readable"),
        Some("01007EF00011E000".to_owned())
    );
}

#[test]
fn an_update_id_is_its_games_base_id_and_a_name_with_no_title_id_names_no_game() {
    let eden = EdenAdapter::new("eden", host());

    let update = eden.launched_game(rom("/roms/Zelda [01007EF00011E800].nsp").as_deref(), &[]);
    let none = eden.launched_game(rom("/roms/Zelda.nsp").as_deref(), &[]);
    let longer_run = eden.launched_game(rom("/roms/0100ABCDEF0123456789.nsp").as_deref(), &[]);

    assert_eq!(
        update.expect("readable"),
        Some("01007EF00011E000".to_owned())
    );
    assert_eq!(none.expect("readable"), None);
    assert_eq!(
        longer_run.expect("readable"),
        None,
        "a longer run of digits is no title id"
    );
}

#[test]
fn ryubing_writes_the_same_id_in_lower_case() {
    let ryubing = RyubingAdapter::new("ryubing", host());

    let found = ryubing.launched_game(rom("/roms/Zelda [01007EF00011E000].nsp").as_deref(), &[]);

    assert_eq!(
        found.expect("readable"),
        Some("01007ef00011e000".to_owned())
    );
}

#[test]
fn cemu_reads_the_title_id_the_arguments_give_after_dash_t() {
    let cemu = CemuAdapter::new("cemu", host());

    let found = cemu.launched_game(None, &args(&["-f", "-t", "00050000101C9500"]));

    assert_eq!(
        found.expect("readable"),
        Some("00050000101c9500".to_owned())
    );
}

#[test]
fn cemu_reads_a_wiiu_file_that_holds_the_title_id() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("Mario Kart 8.wiiu");
    fs::write(&file, "00050000-101C9500\n").expect("write the title id file");
    let cemu = CemuAdapter::new("cemu", host());

    let found = cemu.launched_game(Some(&file), &[]);

    assert_eq!(
        found.expect("readable"),
        Some("00050000101c9500".to_owned())
    );
}

#[test]
fn a_wiiu_file_that_cannot_be_read_is_an_error_and_not_a_game_with_no_id() {
    let cemu = CemuAdapter::new("cemu", host());

    let found = cemu.launched_game(rom("/path/to/missing.wiiu").as_deref(), &[]);

    assert!(found.is_err(), "{found:?}");
}

#[test]
fn a_wua_file_names_no_game() {
    let cemu = CemuAdapter::new("cemu", host());

    let found = cemu.launched_game(rom("/roms/Mario Kart 8.wua").as_deref(), &[]);

    assert_eq!(found.expect("readable"), None);
}

fn disc(name: &str, at: usize, magic: &[u8], id: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut bytes = vec![0u8; 0x400];
    bytes[..magic.len()].copy_from_slice(magic);
    bytes[at..at + id.len()].copy_from_slice(id);
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write a disc image");
    (dir, path)
}

#[test]
fn dolphin_reads_the_game_id_from_the_header_of_an_iso_a_wbfs_and_an_rvz() {
    let dolphin = DolphinAdapter::new("dolphin", host());
    let cases = [
        ("Melee.iso", 0, &b""[..]),
        ("Melee.wbfs", 0x200, &b"WBFS"[..]),
        ("Melee.rvz", 0x58, &b"RVZ\x01"[..]),
        ("Melee.wia", 0x58, &b"WIA\x01"[..]),
    ];
    for (name, at, magic) in cases {
        let (_dir, path) = disc(name, at, magic, b"GALE01");

        let found = dolphin.launched_game(Some(&path), &[]);

        assert_eq!(
            found.expect("readable"),
            Some("GALE01".to_owned()),
            "{name}"
        );
    }
}

#[test]
fn dolphin_names_no_game_for_a_file_that_is_no_disc_it_can_read_cheaply() {
    let dolphin = DolphinAdapter::new("dolphin", host());
    let (_dir, gcz) = disc("Melee.gcz", 0, b"\x01\xc0\x0b\xb1", b"GALE01");
    let (_dir2, junk) = disc("notes.iso", 0, b"", b"\0\0\0\0\0\0");

    assert_eq!(
        dolphin.launched_game(Some(&gcz), &[]).expect("readable"),
        None
    );
    assert_eq!(
        dolphin.launched_game(Some(&junk), &[]).expect("readable"),
        None
    );
}

#[test]
fn dolphin_cannot_read_a_disc_that_is_not_there_and_says_so() {
    let dolphin = DolphinAdapter::new("dolphin", host());

    let found = dolphin.launched_game(rom("/path/to/missing.iso").as_deref(), &[]);

    assert!(found.is_err(), "{found:?}");
}
