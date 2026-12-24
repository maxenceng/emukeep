//! Where RetroArch keeps the files it names after content, before and after a merge moves the
//! content into `Game.m3u/`: the save and state folders `retroarch.cfg` names, with the sort and
//! content-folder switches, and the overrides and remaps of the core.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterError, ContentFolder, ContentKind};
use support::homes::Home;
use support::retroarch::{CONFIG, native};

const CORE: &str = "mednafen_psx_hw_libretro";

fn with_cfg(home: &Home, lines: &str) {
    let cfg = home.path().join(CONFIG).join("retroarch.cfg");
    let mut text = fs::read_to_string(&cfg).expect("read the cfg");
    text.push_str(lines);
    fs::write(cfg, text).expect("write the cfg");
}

fn folders(home: &Home) -> Result<Vec<ContentFolder>, AdapterError> {
    native(home).content_folders(
        CORE,
        Path::new("/roms/psx"),
        Path::new("/roms/psx/Game.m3u"),
    )
}

fn of(folders: &[ContentFolder], kind: ContentKind) -> (PathBuf, PathBuf) {
    let found = folders.iter().find(|f| f.kind == kind).expect("a folder");
    (found.from.clone(), found.to.clone())
}

#[test]
fn saves_with_no_directory_named_sit_beside_the_content_before_and_after() {
    let home = Home::from_fixture("retroarch-native");

    let found = folders(&home).unwrap();

    assert_eq!(
        of(&found, ContentKind::Saves),
        (
            PathBuf::from("/roms/psx"),
            PathBuf::from("/roms/psx/Game.m3u")
        )
    );
    assert_eq!(
        of(&found, ContentKind::States),
        (
            PathBuf::from("/roms/psx"),
            PathBuf::from("/roms/psx/Game.m3u")
        )
    );
}

#[test]
fn a_named_directory_holds_both_unless_the_content_folder_option_is_on() {
    let home = Home::from_fixture("retroarch-native");
    with_cfg(
        &home,
        "savefile_directory = \"/saves\"\nsavestate_directory = \"~/states\"\nsavestates_in_content_dir = \"true\"\n",
    );

    let found = folders(&home).unwrap();

    assert_eq!(
        of(&found, ContentKind::Saves),
        (PathBuf::from("/saves"), PathBuf::from("/saves"))
    );
    assert_eq!(
        of(&found, ContentKind::States).1,
        PathBuf::from("/roms/psx/Game.m3u"),
        "in the content's folder, whatever directory is named"
    );
}

#[test]
fn sorting_by_content_moves_the_files_to_the_folder_named_after_the_new_content_folder() {
    let home = Home::from_fixture("retroarch-native");
    with_cfg(
        &home,
        "savefile_directory = \"/saves\"\nsort_savefiles_by_content_enable = \"true\"\nsort_savefiles_enable = \"true\"\n",
    );

    let found = folders(&home).unwrap();

    assert_eq!(
        of(&found, ContentKind::Saves),
        (
            PathBuf::from("/saves/psx/Beetle PSX HW"),
            PathBuf::from("/saves/Game.m3u/Beetle PSX HW")
        )
    );
}

#[test]
fn overrides_and_remaps_are_in_the_core_folders_of_the_config() {
    let home = Home::from_fixture("retroarch-native");
    let config = home.path().join(CONFIG);

    let found = folders(&home).unwrap();

    let (from, to) = of(&found, ContentKind::Overrides);
    assert_eq!(from, config.join("config/Beetle PSX HW"));
    assert_eq!(from, to);
    assert_eq!(
        of(&found, ContentKind::Remaps).0,
        config.join("config/remaps/Beetle PSX HW")
    );
}

#[test]
fn an_unreadable_setting_or_an_unknown_core_says_why() {
    let home = Home::from_fixture("retroarch-native");
    with_cfg(&home, "savefile_directory = \"saves\"\n");
    let err = folders(&home).unwrap_err().to_string();
    assert!(err.contains("working directory"), "{err}");

    let home = Home::from_fixture("retroarch-native");
    let err = native(&home)
        .content_folders("nothing_libretro", Path::new("/a"), Path::new("/a/b"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("nothing_libretro"), "{err}");
}

#[test]
fn without_a_retroarch_config_there_is_no_install_to_ask() {
    let home = Home::from_fixture("retroarch-never-run");

    let err = folders(&home).unwrap_err();

    assert!(matches!(err, AdapterError::NoInstall { .. }), "{err:?}");
}
