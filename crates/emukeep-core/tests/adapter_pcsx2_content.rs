//! Placing `.pnach` files from `files/` for a game, and enabling patches and cheats by name in
//! the game's settings: from a file placed in the same run, a file already in the patches or
//! cheats folder, and the patches PCSX2 ships (`resources/patches.zip`).

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use emukeep_core::adapters::{Adapter, AdapterError, GameFiles, Host, Pcsx2Adapter, Run};
use emukeep_core::intent::Content;
use support::appimage::StandIn;
use support::homes::Home;

const FILE: &str = "GameSettings.ini";
/// The game of the fixture home, whose settings file exists.
const GAME: &str = "SLUS-21269_28703748";
/// A game PCSX2 ships patches for, in the fixture's `patches.zip`.
const SHIPPED: &str = "SCUS-97113_6F8545DB";
const PNACH: &str = "gametitle=Example\n\n[60 fps]\nauthor=a\npatch=1,EE,00000004,word,00000000\n\n[Skip logos]\npatch=1,EE,00000008,word,00000000\n";

fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

fn native(home: &Home) -> Pcsx2Adapter {
    Pcsx2Adapter::new("pcsx2", native_host(home))
}

/// A `files/` dir holding the given files.
fn files(contents: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    for (path, text) in contents {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        fs::write(path, text).expect("write a content file");
    }
    dir
}

fn place(path: &str) -> Content {
    Content::Place(path.into())
}

fn enable(name: &str) -> Content {
    Content::Enable(name.into())
}

/// Stages `contents` in order into the game's files, as `apply` would, and returns them.
fn stage_all(
    adapter: &dyn Adapter,
    game: &str,
    source: &Path,
    contents: &[Content],
) -> Result<GameFiles, AdapterError> {
    let install = &adapter.installs()[0];
    let mut game_files = GameFiles::new(adapter.open_game(install, game, FILE)?);
    for content in contents {
        adapter.stage_content(
            install,
            game,
            &mut game_files,
            source,
            content,
            &Run::empty(),
        )?;
    }
    Ok(game_files)
}

/// What staging refused with; the files of a game are not `Debug`.
fn refusal(result: Result<GameFiles, AdapterError>) -> AdapterError {
    match result {
        Ok(_) => panic!("staging was not refused"),
        Err(err) => err,
    }
}

fn save(files: &GameFiles) {
    for file in files.changed() {
        file.save().expect("saved");
    }
}

fn root(home: &Home) -> PathBuf {
    home.path().join(".config/PCSX2")
}

fn settings(files: &GameFiles) -> &str {
    files
        .settings_file()
        .expect("one settings file")
        .codec
        .render()
}

#[test]
fn a_placed_file_is_written_as_the_games_pnach_in_the_patches_folder() {
    let home = Home::from_fixture("pcsx2-native");
    let source = files(&[("pcsx2/fps.pnach", PNACH)]);

    let staged = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("pcsx2/fps.pnach")],
    )
    .expect("staged");

    let destination = root(&home).join("patches/SLUS-21269_28703748.pnach");
    assert!(!destination.exists(), "staging writes nothing");
    assert_eq!(staged.beside.len(), 1);
    assert_eq!(staged.beside[0].path, destination);
    assert_eq!(staged.beside[0].codec.render(), PNACH);
    assert!(
        !staged.settings_file().expect("one settings file").changed(),
        "the settings are only touched by an enable"
    );
    save(&staged);
    assert_eq!(fs::read_to_string(destination).expect("created"), PNACH);
}

#[test]
fn a_file_whose_parent_folder_is_cheats_goes_to_the_cheats_folder() {
    let home = Home::from_fixture("pcsx2-native");
    let source = files(&[
        ("pcsx2/cheats/infinite.pnach", PNACH),
        ("pcsx2/cheatsheet/other.pnach", PNACH),
        ("cheats/pcsx2/top.pnach", PNACH),
    ]);
    let adapter = native(&home);
    let at = |relative: &str| {
        stage_all(&adapter, GAME, source.path(), &[place(relative)])
            .expect("staged")
            .beside[0]
            .path
            .clone()
    };

    assert_eq!(
        at("pcsx2/cheats/infinite.pnach"),
        root(&home).join("cheats/SLUS-21269_28703748.pnach")
    );
    // Only the immediate parent counts, and only by that exact name.
    assert_eq!(
        at("pcsx2/cheatsheet/other.pnach"),
        root(&home).join("patches/SLUS-21269_28703748.pnach")
    );
    assert_eq!(
        at("cheats/pcsx2/top.pnach"),
        root(&home).join("patches/SLUS-21269_28703748.pnach")
    );
}

#[test]
fn moved_patches_and_cheats_folders_are_followed() {
    let home = Home::from_fixture("pcsx2-native");
    let ini = root(&home).join("inis/PCSX2.ini");
    let moved = home.path().join("elsewhere");
    let text = fs::read_to_string(&ini).expect("read the ini");
    fs::write(
        &ini,
        text.replace("Patches = patches", "Patches = my/patches")
            .replace(
                "Cheats = cheats",
                &format!("Cheats = {}/cheats", moved.display()),
            ),
    )
    .expect("write the ini");
    let source = files(&[("a.pnach", PNACH), ("cheats/b.pnach", PNACH)]);
    let adapter = native(&home);

    let patches = stage_all(&adapter, GAME, source.path(), &[place("a.pnach")]).expect("staged");
    let cheats =
        stage_all(&adapter, GAME, source.path(), &[place("cheats/b.pnach")]).expect("staged");

    assert_eq!(
        patches.beside[0].path,
        root(&home).join("my/patches/SLUS-21269_28703748.pnach")
    );
    assert_eq!(
        cheats.beside[0].path,
        moved.join("cheats/SLUS-21269_28703748.pnach")
    );
}

#[test]
fn an_identical_file_is_left_untouched_and_a_different_one_is_replaced() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let first = files(&[("fps.pnach", PNACH)]);
    save(&stage_all(&adapter, GAME, first.path(), &[place("fps.pnach")]).expect("staged"));
    let destination = root(&home).join("patches/SLUS-21269_28703748.pnach");

    let same = stage_all(&adapter, GAME, first.path(), &[place("fps.pnach")]).expect("staged");
    assert_eq!(same.changed().count(), 0, "nothing to save");

    // A patch corrected in files/ reaches PCSX2: the old file is not merged with, nor kept beside.
    let corrected = "[60 fps]\npatch=1,EE,00000004,word,11111111\n";
    let second = files(&[("fps.pnach", corrected)]);
    let replaced = stage_all(&adapter, GAME, second.path(), &[place("fps.pnach")]).expect("staged");
    assert_eq!(replaced.changed().count(), 1);
    save(&replaced);
    assert_eq!(fs::read_to_string(&destination).expect("read"), corrected);
    let in_folder: Vec<_> = fs::read_dir(root(&home).join("patches"))
        .expect("read")
        .collect();
    assert_eq!(in_folder.len(), 1, "no second file beside it");
}

#[test]
fn a_pnach_placed_with_no_game_is_refused_and_so_is_anything_that_is_not_a_pnach_or_not_inside_files()
 {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let source = files(&[("fps.pnach", PNACH), ("notes.txt", "x")]);

    let global = adapter.place_content(source.path(), Path::new("fps.pnach"));
    assert!(
        matches!(global, Err(AdapterError::Unsupported(_))),
        "{global:?}"
    );
    assert!(
        global.expect_err("refused").to_string().contains("game"),
        "the refusal says a game is needed"
    );
    assert!(!root(&home).join("patches").exists(), "nothing was written");

    for refused in ["notes.txt", "../fps.pnach", "missing.pnach"] {
        let err = stage_all(&adapter, GAME, source.path(), &[place(refused)]);
        assert!(err.is_err(), "{refused}");
    }
}

fn enables_of(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("Enable = "))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_patch_placed_in_the_same_run_can_be_enabled() {
    let home = Home::from_fixture("pcsx2-native");
    let source = files(&[("fps.pnach", PNACH)]);

    let staged = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("fps.pnach"), enable("60 fps")],
    )
    .expect("staged");

    assert_eq!(
        settings(&staged),
        "[EmuCore/GS]\nupscale_multiplier = 2\n[Patches]\nEnable = 60 fps\n"
    );
    assert_eq!(staged.changed().count(), 2, "the settings and the pnach");
}

#[test]
fn a_patch_already_in_the_patches_folder_can_be_enabled_whatever_its_file_is_called() {
    let home = Home::from_fixture("pcsx2-native");
    let patches = root(&home).join("patches");
    fs::create_dir_all(&patches).expect("create patches/");
    // PCSX2 reads `<serial>_<crc>*.pnach` and `<crc>*.pnach`, and no other file.
    fs::write(
        patches.join("SLUS-21269_28703748 extras.pnach"),
        "[Extra]\npatch=1,EE,0,word,0\n",
    )
    .expect("write");
    fs::write(
        patches.join("28703748.pnach"),
        "[No serial]\npatch=1,EE,0,word,0\n",
    )
    .expect("write");
    fs::write(
        patches.join("other.pnach"),
        "[Not this game]\npatch=1,EE,0,word,0\n",
    )
    .expect("write");
    let adapter = native(&home);
    let nowhere = Path::new("/nonexistent");

    for name in ["Extra", "No serial"] {
        let staged = stage_all(&adapter, GAME, nowhere, &[enable(name)]).expect(name);
        assert_eq!(enables_of(settings(&staged)), [name]);
        assert!(staged.beside.is_empty());
    }
    let refused = stage_all(&adapter, GAME, nowhere, &[enable("Not this game")]);
    assert!(matches!(
        refusal(refused),
        AdapterError::ContentNotFound { .. }
    ));
}

#[test]
fn a_patch_a_placed_file_replaces_is_no_longer_there_to_enable() {
    let home = Home::from_fixture("pcsx2-native");
    let patches = root(&home).join("patches");
    fs::create_dir_all(&patches).expect("create patches/");
    fs::write(
        patches.join("SLUS-21269_28703748.pnach"),
        "[Old name]\npatch=1,EE,0,word,0\n",
    )
    .expect("write");
    let source = files(&[("fps.pnach", PNACH)]);

    let refused = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("fps.pnach"), enable("Old name")],
    );

    assert!(matches!(
        refusal(refused),
        AdapterError::ContentNotFound { .. }
    ));
}

#[test]
fn a_patch_pcsx2_ships_is_enabled_from_each_kind_of_install() {
    let nowhere = Path::new("/nonexistent");
    let from_zip = || {
        std::fs::read(
            support::fixtures()
                .join("homes/pcsx2-native/home/usr/share/PCSX2/resources/patches.zip"),
        )
        .expect("the fixture zip")
    };

    let native_home = Home::from_fixture("pcsx2-native");
    let flatpak_home = Home::from_fixture("pcsx2-flatpak");
    let image_home = Home::from_fixture("pcsx2-appimage");
    let runtime = Arc::new(
        StandIn::new()
            .release("v2.9.219")
            .member("usr/bin/resources/patches.zip", &from_zip()),
    );
    let adapters: [(&str, Box<dyn Adapter>); 3] = [
        ("native", Box::new(native(&native_home))),
        (
            "flatpak",
            Box::new(Pcsx2Adapter::new("pcsx2", Host::at(flatpak_home.path()))),
        ),
        (
            "appimage",
            Box::new(Pcsx2Adapter::with_runtime(
                "pcsx2",
                Host::at(image_home.path()),
                runtime.clone(),
            )),
        ),
    ];

    for (kind, adapter) in &adapters {
        // ICO's shipped `60 fps`, in the entry named with the game's serial and CRC.
        let staged =
            stage_all(adapter.as_ref(), SHIPPED, nowhere, &[enable("60 fps")]).expect(kind);
        assert_eq!(
            settings(&staged),
            "[Patches]\nEnable = 60 fps\n",
            "{kind}: created holding only what the entry writes"
        );
        // An entry named by the CRC alone, which PCSX2 looks for when there is none with the serial.
        let crc_only = stage_all(
            adapter.as_ref(),
            "SLUS-20000_FF3DB201",
            nowhere,
            &[enable("Crc only patch")],
        )
        .expect(kind);
        assert_eq!(
            enables_of(settings(&crc_only)),
            ["Crc only patch"],
            "{kind}"
        );
    }
    assert_eq!(
        runtime
            .asked()
            .iter()
            .filter(|(_, p)| p.ends_with("patches.zip"))
            .count(),
        1,
        "the AppImage's zip is unpacked once and kept for the second game"
    );
}

#[test]
fn shipped_patches_are_not_used_when_a_file_of_the_game_has_an_unlabelled_patch() {
    let home = Home::from_fixture("pcsx2-native");
    let patches = root(&home).join("patches");
    fs::create_dir_all(&patches).expect("create patches/");
    // An unnamed patch makes PCSX2 leave the shipped patches of the game unused.
    fs::write(
        patches.join("SCUS-97113_6F8545DB.pnach"),
        "patch=1,EE,00000000,word,00000000\n[Mine]\npatch=1,EE,1,word,1\n",
    )
    .expect("write");
    let adapter = native(&home);
    let nowhere = Path::new("/nonexistent");

    let refused = stage_all(&adapter, SHIPPED, nowhere, &[enable("60 fps")]);
    assert!(matches!(
        refusal(refused),
        AdapterError::ContentNotFound { .. }
    ));
    let own = stage_all(&adapter, SHIPPED, nowhere, &[enable("Mine")]).expect("its own patch");
    assert_eq!(enables_of(settings(&own)), ["Mine"]);

    // A name before the first patch line is a labelled file: the shipped patches stay in use.
    fs::write(
        patches.join("SCUS-97113_6F8545DB.pnach"),
        "[Mine]\npatch=1,EE,1,word,1\n",
    )
    .expect("write");
    assert!(stage_all(&adapter, SHIPPED, nowhere, &[enable("60 fps")]).is_ok());
}

#[test]
fn enabling_keeps_the_other_enables_takes_the_name_off_the_disable_list_and_adds_it_once() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = adapter.game_file(install, GAME, FILE).expect("a path");
    fs::write(
        &path,
        "[EmuCore/GS]\nupscale_multiplier = 2\n\n[Patches]\nEnable = Widescreen 16:9\nDisable = 60 fps\nDisable = Other\nEnable = 60 fps\n\n[Cheats]\nEnable = Infinite\n",
    )
    .expect("write the settings");
    let source = files(&[("fps.pnach", PNACH)]);

    let once = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("fps.pnach"), enable("60 fps")],
    )
    .expect("staged");
    assert_eq!(
        settings(&once),
        "[EmuCore/GS]\nupscale_multiplier = 2\n\n[Patches]\nEnable = Widescreen 16:9\nDisable = Other\nEnable = 60 fps\n\n[Cheats]\nEnable = Infinite\n",
        "in Enable and in Disable: left once in Enable, gone from Disable"
    );

    let before = settings(&once).to_owned();
    let mut twice = once;
    adapter
        .stage_content(
            install,
            GAME,
            &mut twice,
            source.path(),
            &enable("60 fps"),
            &Run::empty(),
        )
        .expect("staged");
    assert_eq!(settings(&twice), before);
}

#[test]
fn enabling_twice_changes_nothing() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let source = files(&[("fps.pnach", PNACH)]);
    let first = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("fps.pnach"), enable("60 fps")],
    )
    .expect("staged");
    let once = settings(&first).to_owned();
    save(&first);

    let again = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("fps.pnach"), enable("60 fps")],
    )
    .expect("staged");

    assert_eq!(settings(&again), once);
    assert_eq!(again.changed().count(), 0);
}

const CHEATS: &str = "[Infinite health]\npatch=0,EE,00000010,word,00000000\n";

fn with_cheat(home: &Home) {
    let cheats = root(home).join("cheats");
    fs::create_dir_all(&cheats).expect("create cheats/");
    fs::write(cheats.join("SLUS-21269_28703748.pnach"), CHEATS).expect("write");
}

#[test]
fn a_cheat_is_enabled_under_cheats_and_turns_cheats_on_for_the_game() {
    let home = Home::from_fixture("pcsx2-native");
    with_cheat(&home);

    let staged = stage_all(
        &native(&home),
        GAME,
        Path::new("/nonexistent"),
        &[enable("Infinite health")],
    )
    .expect("staged");

    assert_eq!(
        settings(&staged),
        "[EmuCore/GS]\nupscale_multiplier = 2\n[Cheats]\nEnable = Infinite health\n[EmuCore]\nEnableCheats = true\n"
    );
}

#[test]
fn a_cheat_placed_in_the_same_run_counts_and_cheats_already_on_stay_untouched() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = adapter.game_file(install, GAME, FILE).expect("a path");
    fs::write(&path, "[EmuCore]\nEnableCheats = false\nOther = 1\n").expect("write");
    let source = files(&[("cheats/infinite.pnach", CHEATS)]);

    let staged = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("cheats/infinite.pnach"), enable("Infinite health")],
    )
    .expect("staged");

    assert_eq!(
        settings(&staged),
        "[EmuCore]\nEnableCheats = true\nOther = 1\n[Cheats]\nEnable = Infinite health\n"
    );
    assert_eq!(
        staged.beside[0].path,
        root(&home).join("cheats/SLUS-21269_28703748.pnach")
    );
}

#[test]
fn a_name_in_both_patches_and_cheats_is_a_patch() {
    let home = Home::from_fixture("pcsx2-native");
    with_cheat(&home);
    let patches = root(&home).join("patches");
    fs::create_dir_all(&patches).expect("create patches/");
    fs::write(
        patches.join("SLUS-21269_28703748.pnach"),
        "[Infinite health]\npatch=1,EE,0,word,0\n",
    )
    .expect("write");

    let staged = stage_all(
        &native(&home),
        GAME,
        Path::new("/nonexistent"),
        &[enable("Infinite health")],
    )
    .expect("staged");

    assert_eq!(
        settings(&staged),
        "[EmuCore/GS]\nupscale_multiplier = 2\n[Patches]\nEnable = Infinite health\n",
        "no cheat entry, and cheats are not turned on"
    );
}

#[test]
fn a_name_found_nowhere_is_refused_naming_the_patch_and_the_game_and_nothing_is_written() {
    let home = Home::from_fixture("pcsx2-native");
    with_cheat(&home);
    let before = support::doctor::snapshot(home.path());
    let source = files(&[("fps.pnach", PNACH)]);

    let err = stage_all(
        &native(&home),
        GAME,
        source.path(),
        &[place("fps.pnach"), enable("No such patch")],
    )
    .err()
    .expect("refused");

    assert!(matches!(err, AdapterError::ContentNotFound { .. }), "{err}");
    let text = err.to_string();
    assert!(
        text.contains("`No such patch`") && text.contains(&format!("`{GAME}`")),
        "{text}"
    );
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

/// The reason an enable of the shipped `60 fps` gives when the shipped patches cannot be read.
fn unreadable_reason(adapter: &dyn Adapter) -> String {
    let nowhere = Path::new("/nonexistent");
    let err = refusal(stage_all(adapter, SHIPPED, nowhere, &[enable("60 fps")]));
    assert!(
        matches!(err, AdapterError::ShippedContentUnreadable { .. }),
        "{err}"
    );
    let reason = err.to_string();
    assert!(
        reason.contains("60 fps") && reason.contains(SHIPPED),
        "{reason}"
    );
    reason
}

#[test]
fn an_appimage_that_cannot_be_run_is_named_as_why_a_patch_was_not_found() {
    let home = Home::from_fixture("pcsx2-appimage");
    let adapter =
        |runtime| Pcsx2Adapter::with_runtime("pcsx2", Host::at(home.path()), Arc::new(runtime));

    let unrunnable = unreadable_reason(&adapter(StandIn::unrunnable()));
    assert!(unrunnable.contains("pcsx2-Qt.AppImage"), "{unrunnable}");
    assert!(unrunnable.contains("not executable"), "{unrunnable}");

    // It runs, but holds no patches where they are expected.
    let without = unreadable_reason(&adapter(StandIn::new()));
    assert!(without.contains("resources/patches.zip"), "{without}");
}

#[test]
fn a_damaged_patches_zip_is_named_as_why_a_patch_was_not_found() {
    let home = Home::from_fixture("pcsx2-native");
    let zip = home.path().join("usr/share/PCSX2/resources/patches.zip");
    fs::write(&zip, "not a zip").expect("damage the zip");

    let reason = unreadable_reason(&native(&home));

    assert!(reason.contains(&zip.display().to_string()), "{reason}");
    assert!(reason.contains("not a zip file"), "{reason}");
}

#[test]
fn unreadable_shipped_patches_do_not_stop_a_patch_or_a_cheat_the_game_has() {
    let home = Home::from_fixture("pcsx2-appimage");
    let adapter = Pcsx2Adapter::with_runtime(
        "pcsx2",
        Host::at(home.path()),
        Arc::new(StandIn::unrunnable()),
    );
    let source = files(&[("fps.pnach", PNACH), ("cheats/fps.pnach", PNACH)]);

    for (file, section) in [("fps.pnach", "[Patches]"), ("cheats/fps.pnach", "[Cheats]")] {
        let contents = [place(file), enable("60 fps")];
        let staged = stage_all(&adapter, SHIPPED, source.path(), &contents).expect(file);
        assert!(settings(&staged).contains(section), "{file}");
    }
}

#[test]
fn two_different_files_placed_for_one_game_are_refused_and_the_same_one_twice_is_not() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let source = files(&[
        ("fps.pnach", PNACH),
        ("copy.pnach", PNACH),
        ("wide.pnach", "[Widescreen]\npatch=1,EE,0,word,0\n"),
        ("cheats/infinite.pnach", CHEATS),
    ]);

    let err = refusal(stage_all(
        &adapter,
        GAME,
        source.path(),
        &[place("fps.pnach"), place("wide.pnach")],
    ));
    assert!(matches!(err, AdapterError::ContentConflict { .. }), "{err}");
    let reason = err.to_string();
    assert!(
        reason.contains("wide.pnach") && reason.contains(GAME),
        "{reason}"
    );

    let staged = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[
            place("fps.pnach"),
            place("copy.pnach"),
            place("cheats/infinite.pnach"),
        ],
    )
    .expect("one file of patches and one of cheats");
    assert_eq!(staged.beside.len(), 2);
}

#[test]
fn a_file_that_is_not_utf_8_is_replaced_like_any_other() {
    let home = Home::from_fixture("pcsx2-native");
    let destination = root(&home).join("patches/SLUS-21269_28703748.pnach");
    fs::create_dir_all(destination.parent().expect("a parent")).expect("create patches/");
    fs::write(&destination, b"[60 fps]\nauthor=Andr\xe9\n").expect("write Latin-1");
    let source = files(&[("fps.pnach", PNACH)]);

    let staged =
        stage_all(&native(&home), GAME, source.path(), &[place("fps.pnach")]).expect("staged");
    save(&staged);

    assert_eq!(fs::read_to_string(&destination).expect("read"), PNACH);
}

#[test]
fn sections_and_keys_are_found_whatever_their_case_as_pcsx2_finds_them() {
    let home = Home::from_fixture("pcsx2-native");
    with_cheat(&home);
    let adapter = native(&home);
    let path = adapter
        .game_file(&adapter.installs()[0], GAME, FILE)
        .expect("a path");
    fs::write(
        &path,
        "[emucore]\r\nenablecheats = false\r\n[patches]\r\ndisable = 60 fps\r\nenable = Other\r\n",
    )
    .expect("write the settings");
    let source = files(&[("fps.pnach", PNACH)]);

    let staged = stage_all(
        &adapter,
        GAME,
        source.path(),
        &[
            place("fps.pnach"),
            enable("60 fps"),
            enable("Infinite health"),
        ],
    )
    .expect("staged");

    assert_eq!(
        settings(&staged),
        "[emucore]\r\nenablecheats = true\r\n[patches]\r\nenable = Other\r\nEnable = 60 fps\r\n[Cheats]\r\nEnable = Infinite health\r\n"
    );
}

#[test]
fn a_placed_file_with_an_unlabelled_patch_also_turns_off_the_shipped_patches() {
    let home = Home::from_fixture("pcsx2-native");
    let source = files(&[("fix.pnach", "patch=1,EE,0,word,0\n")]);

    let refused = stage_all(
        &native(&home),
        SHIPPED,
        source.path(),
        &[place("fix.pnach"), enable("60 fps")],
    );

    assert!(matches!(
        refusal(refused),
        AdapterError::ContentNotFound { .. }
    ));
}

#[test]
fn a_folder_is_read_as_text_and_an_empty_one_is_the_default() {
    let source = files(&[("fps.pnach", PNACH)]);
    for (value, folder) in [("2024", "2024"), ("2024.10", "2024.10"), ("", "patches")] {
        let home = Home::from_fixture("pcsx2-native");
        let ini = root(&home).join("inis/PCSX2.ini");
        let text = fs::read_to_string(&ini).expect("read the ini");
        fs::write(
            &ini,
            text.replace("Patches = patches", &format!("Patches = {value}")),
        )
        .expect("write the ini");

        let staged =
            stage_all(&native(&home), GAME, source.path(), &[place("fps.pnach")]).expect("staged");

        assert_eq!(
            staged.beside[0].path,
            root(&home).join(folder).join("SLUS-21269_28703748.pnach"),
            "`Patches = {value}`"
        );
    }
}

#[test]
fn a_config_that_cannot_be_read_stops_per_game_files_instead_of_guessing_the_folders() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let mut game_files = GameFiles::new(adapter.open_game(install, GAME, FILE).expect("opened"));
    let source = files(&[("fps.pnach", PNACH)]);
    fs::write(
        root(&home).join("inis/PCSX2.ini"),
        b"[Folders]\nPatches = caf\xe9\n",
    )
    .expect("write Latin-1");
    let install = &adapter.installs()[0];

    assert!(adapter.game_file(install, GAME, FILE).is_err());
    let staged = adapter.stage_content(
        install,
        GAME,
        &mut game_files,
        source.path(),
        &place("fps.pnach"),
        &Run::empty(),
    );
    assert!(
        matches!(staged, Err(AdapterError::Io { ref path, .. }) if path.ends_with("PCSX2.ini")),
        "{staged:?}"
    );
}
