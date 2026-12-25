//! Wii U image files (`.wua`, `.wud`, `.wux`, `.wuhb`): into ES-DE's `wiiu` folder, with the
//! name and size that say a copy is the same one.

mod support;

use emukeep_core::import::pass::Found;
use support::wiiu::WiiuHome;

fn imported(found: &[Found]) -> &str {
    match found {
        [Found::Imported(what)] => what,
        other => panic!("not one import: {other:?}"),
    }
}

#[test]
fn an_image_goes_to_es_des_wiiu_folder() {
    let home = WiiuHome::new();
    for extension in ["wua", "wud", "wux", "wuhb"] {
        let name = format!("Game.{extension}");
        let file = home.download(&name, b"image");

        let found = home.import(&file, "Game");

        assert!(imported(&found).contains(&name), "{found:?}");
        assert_eq!(
            std::fs::read(home.path(&format!("roms/wiiu/{name}"))).expect("placed"),
            b"image"
        );
        assert!(!file.exists(), "it was moved");
    }
}

#[test]
fn a_file_of_the_same_name_and_size_is_already_in_the_library() {
    let home = WiiuHome::new();
    home.write("roms/wiiu/Game.wua", "12345");
    let file = home.download("Game.wua", b"abcde");

    let found = home.import(&file, "Game");

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(what)] if what.contains("Game.wua")),
        "{found:?}"
    );
    assert!(file.exists(), "the pass trashes it, not the importer");
    assert_eq!(home.names("roms/wiiu"), ["Game.wua"]);
}

#[test]
fn the_same_name_with_another_size_is_placed_with_a_number() {
    let home = WiiuHome::new();
    home.write("roms/wiiu/Game.wua", "1234");
    let first = home.download("Game.wua", b"abcde");
    imported(&home.import(&first, "Game"));
    let second = home.download("Game.wua", b"abcdef");

    imported(&home.import(&second, "Game"));

    assert_eq!(
        home.names("roms/wiiu"),
        ["Game (2).wua", "Game (3).wua", "Game.wua"]
    );
    assert_eq!(home.read("roms/wiiu/Game (3).wua"), "abcdef");
}

#[test]
fn a_folder_of_images_imports_each_and_a_file_that_is_no_image_is_nothing() {
    let home = WiiuHome::new();
    home.download("Pack/a.wud", b"a");
    home.download("Pack/deep/b.wux", b"b");
    home.download("Pack/readme.txt", b"c");

    let found = home.import(&home.path("Downloads/wiiu/Pack"), "Pack");

    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(home.names("roms/wiiu"), ["a.wud", "b.wux"]);
    assert!(
        home.import(&home.download("x.txt", b"x"), "x").is_empty(),
        "nothing recognised"
    );
}

#[test]
fn without_es_de_an_image_fails_with_the_reason() {
    let home = WiiuHome::new();
    std::fs::remove_dir_all(home.path("ES-DE")).expect("remove");
    let file = home.download("Game.wua", b"abcde");

    let found = home.import(&file, "Game");

    assert!(
        matches!(found.as_slice(), [Found::Failed { reason, .. }] if reason.contains("ES-DE was not found")),
        "{found:?}"
    );
    assert!(file.exists());
}

#[test]
fn an_image_is_placed_whole_across_drives() {
    let home = WiiuHome::new();
    let elsewhere = tempfile::tempdir_in("/dev/shm").expect("a folder in /dev/shm");
    let file = elsewhere.path().join("Game.wua");
    std::fs::write(&file, b"abcde").expect("write");

    imported(&home.import(&file, "Game"));

    assert_eq!(home.read("roms/wiiu/Game.wua"), "abcde");
    assert!(!file.exists(), "the source is gone once the copy is whole");
    assert!(
        home.names("roms/wiiu")
            .iter()
            .all(|name| !name.starts_with('.')),
        "no partial file is left"
    );
}
