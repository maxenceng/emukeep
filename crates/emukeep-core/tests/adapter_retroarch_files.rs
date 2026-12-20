//! RetroArch's logical files: where each is, what a new one starts as, and which cores are known.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, AdapterError};
use emukeep_core::intent::{NativeKey, Value};
use support::homes::Home;
use support::retroarch::{CONFIG, append_to_config, flatpak, native, replace_config};

fn key(file: &str, name: &str) -> NativeKey {
    NativeKey::new(file, None, name)
}

fn text(adapter: &dyn Adapter, file: &str) -> String {
    let install = &adapter.installs()[0];
    adapter
        .open(install, file)
        .expect("opened")
        .codec
        .render()
        .to_owned()
}

#[test]
fn a_cores_override_options_and_remaps_are_where_retroarch_reads_them() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];

    for (file, relative) in [
        ("Flycast.cfg", "config/Flycast/Flycast.cfg"),
        ("Flycast.opt", "config/Flycast/Flycast.opt"),
        ("Flycast.rmp", "config/remaps/Flycast/Flycast.rmp"),
        (
            "Flycast/Dreamcast Racing.opt",
            "config/Flycast/Dreamcast Racing.opt",
        ),
        (
            "Flycast/New Folder.rmp",
            "config/remaps/Flycast/New Folder.rmp",
        ),
        ("Flycast/New Folder.cfg", "config/Flycast/New Folder.cfg"),
    ] {
        assert_eq!(
            adapter.file_path(install, file).ok(),
            Some(home.path().join(CONFIG).join(relative)),
            "{file}"
        );
    }
    assert_eq!(
        adapter.file_path(install, "retroarch.cfg").ok(),
        Some(home.path().join(CONFIG).join("retroarch.cfg"))
    );
    assert_eq!(adapter.file_path(install, "qt-config.ini").ok(), None);
}

#[test]
fn the_flatpak_keeps_them_under_its_own_config_folder() {
    let home = Home::from_fixture("retroarch-flatpak");
    let adapter = flatpak(&home);
    let install = &adapter.installs()[0];

    assert_eq!(
        adapter.file_path(install, "Flycast.opt").ok(),
        Some(
            home.path().join(
                ".var/app/org.libretro.RetroArch/config/retroarch/config/Flycast/Flycast.opt"
            )
        )
    );
    assert!(text(&adapter, "Flycast.opt").contains("reicast_internal_resolution"));
}

#[test]
fn the_settings_for_the_folders_are_followed_and_an_empty_config_folder_is_the_folder_of_the_cfg() {
    let home = Home::from_fixture("retroarch-native");
    let elsewhere = home.path().join("elsewhere");
    for dir in ["cfg", "rm", "ch"] {
        fs::create_dir_all(elsewhere.join(dir).join("Flycast")).expect("create");
    }
    fs::write(elsewhere.join("cfg/Flycast/Flycast.opt"), "a = \"1\"\n").expect("write");
    append_to_config(
        &home,
        &format!(
            "rgui_config_directory = \"{0}/cfg\"\ninput_remapping_directory = \"~/elsewhere/rm\"\ncheat_database_path = \"{0}/ch\"\n",
            elsewhere.display()
        ),
    );
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    assert_eq!(
        adapter.file_path(install, "Flycast.opt").ok(),
        Some(elsewhere.join("cfg/Flycast/Flycast.opt"))
    );
    assert_eq!(
        adapter.file_path(install, "Flycast.rmp").ok(),
        Some(elsewhere.join("rm/Flycast/Flycast.rmp"))
    );
    assert_eq!(text(&adapter, "Flycast.opt"), "a = \"1\"\n");

    // Set but empty: RetroArch's `retroarch.cfg` folder is the config folder.
    let home = Home::from_fixture("retroarch-native");
    append_to_config(&home, "rgui_config_directory = \"\"\n");
    fs::create_dir_all(home.path().join(CONFIG).join("Flycast")).expect("create");
    let adapter = native(&home);
    assert_eq!(
        adapter
            .file_path(&adapter.installs()[0], "Flycast.cfg")
            .ok(),
        Some(home.path().join(CONFIG).join("Flycast/Flycast.cfg"))
    );
}

#[test]
fn a_remaps_or_cheat_folder_that_is_empty_refuses_the_files_that_need_it() {
    let home = Home::from_fixture("retroarch-native");
    append_to_config(&home, "input_remapping_directory = \"\"\n");
    let adapter = native(&home);
    let err = adapter
        .open(&adapter.installs()[0], "Flycast.rmp")
        .err()
        .expect("refused");
    assert!(
        matches!(&err, AdapterError::FileRefused { reason, .. } if reason.contains("no remaps")),
        "{err:?}"
    );
}

#[test]
fn a_file_that_is_not_there_opens_empty_for_an_override_and_is_not_made_until_saved() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = home
        .path()
        .join(CONFIG)
        .join("config/Beetle PSX HW/New Folder.cfg");

    let open = adapter
        .open(install, "Beetle PSX HW/New Folder.cfg")
        .expect("opened");

    assert_eq!(open.path, path);
    assert_eq!(open.original, "");
    assert_eq!(open.codec.render(), "");
    assert!(!open.changed());
    assert!(!path.exists());
}

#[test]
fn a_new_folders_options_or_remaps_file_starts_as_a_copy_of_the_cores_and_an_override_does_not() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);

    let options = text(&adapter, "Flycast/New Folder.opt");
    assert_eq!(options, text(&adapter, "Flycast.opt"));
    assert!(options.contains("reicast_internal_resolution"));
    assert_eq!(
        text(&adapter, "Flycast/New Folder.rmp"),
        text(&adapter, "Flycast.rmp")
    );
    assert_eq!(text(&adapter, "Flycast/New Folder.cfg"), "");
    // No core file to copy: nothing but the entries.
    assert_eq!(text(&adapter, "Beetle PSX HW/New Folder.rmp"), "");

    let install = &adapter.installs()[0];
    let copy = adapter
        .open(install, "Flycast/New Folder.opt")
        .expect("opened");
    assert_eq!(copy.original, "");
    assert!(
        copy.changed(),
        "the copy is saved when the folder's file is staged"
    );
}

#[test]
fn a_folders_file_that_exists_is_not_replaced_by_a_copy() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);

    let open = adapter
        .open(&adapter.installs()[0], "Flycast/Dreamcast Racing.opt")
        .expect("opened");

    assert!(open.codec.render().contains("\"disabled\""));
    assert_eq!(open.original, open.codec.render());
}

#[test]
fn a_games_file_is_named_after_the_game_and_a_new_options_file_starts_as_the_cores() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];

    assert_eq!(
        adapter.game_file(install, "Crazy Taxi", "Flycast.opt"),
        Ok(home
            .path()
            .join(CONFIG)
            .join("config/Flycast/Crazy Taxi.opt"))
    );
    assert_eq!(
        adapter.game_file(install, "Crazy Taxi", "Flycast.rmp"),
        Ok(home
            .path()
            .join(CONFIG)
            .join("config/remaps/Flycast/Crazy Taxi.rmp"))
    );
    let existing = adapter
        .open_game(install, "Crazy Taxi", "Flycast.opt")
        .expect("opened");
    assert!(existing.codec.render().contains("1280x960"));
    assert!(!existing.changed());

    let new_options = adapter
        .open_game(install, "Jet Set", "Flycast.opt")
        .expect("opened");
    assert_eq!(new_options.codec.render(), text(&adapter, "Flycast.opt"));
    assert!(new_options.changed());
    let new_override = adapter
        .open_game(install, "Jet Set", "Flycast.cfg")
        .expect("opened");
    assert_eq!(new_override.codec.render(), "");
    assert!(!new_override.changed());
    let no_core_file = adapter
        .open_game(install, "Jet Set", "Beetle PSX HW.rmp")
        .expect("opened");
    assert_eq!(no_core_file.codec.render(), "");
}

#[test]
fn a_game_has_only_the_cores_own_names_and_an_id_with_a_slash_or_none_is_refused() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];

    for file in ["retroarch.cfg", "Flycast/Folder.opt", "config.yml"] {
        assert!(
            adapter.game_file(install, "Crazy Taxi", file).is_err(),
            "{file}"
        );
        assert!(
            adapter.open_game(install, "Crazy Taxi", file).is_err(),
            "{file}"
        );
    }
    for id in ["", "a/b", ".."] {
        assert!(
            adapter.open_game(install, id, "Flycast.opt").is_err(),
            "{id:?}"
        );
    }
}

#[test]
fn a_core_nothing_names_is_refused_naming_the_core_and_nothing_is_created() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let before = support::files_under(home.path());

    for file in ["Flycats.opt", "Flycats/Folder.cfg", "Flycats.rmp"] {
        let err = adapter.open(install, file).err().expect(file);
        assert!(
            matches!(&err, AdapterError::FileRefused { reason, .. } if reason.contains("`Flycats`")),
            "{file}: {err:?}"
        );
        assert!(err.to_string().contains(file), "{err}");
    }
    let err = adapter
        .open_game(install, "Crazy Taxi", "Flycats.opt")
        .err()
        .expect("refused");
    assert!(err.to_string().contains("Flycats"), "{err}");
    assert_eq!(support::files_under(home.path()), before);
}

#[test]
fn a_core_with_only_an_info_file_or_only_a_folder_is_known() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];

    // Info only: `Mupen64Plus-Next` has an info file and no folder.
    let info_only = adapter
        .open(install, "Mupen64Plus-Next.opt")
        .expect("opened");
    assert_eq!(info_only.codec.render(), "");
    // Folder only: `dolphin_emu` is the folder the Dolphin core makes, named by no info file.
    let folder_only = adapter.open(install, "dolphin_emu.opt").expect("opened");
    assert!(folder_only.codec.render().contains("dolphin_efb_scale"));
}

#[test]
fn the_info_files_are_read_from_the_cfgs_info_folder_and_from_what_the_install_ships() {
    let home = Home::from_fixture("retroarch-flatpak");
    let adapter = flatpak(&home);
    // `Mupen64Plus-Next`: only the Flatpak's shipped info names it.
    assert!(
        adapter
            .open(&adapter.installs()[0], "Mupen64Plus-Next.opt")
            .is_ok()
    );

    let home = Home::from_fixture("retroarch-appimage");
    let (adapter, _) = support::retroarch::appimage(&home, support::appimage::StandIn::new());
    // Named by `libretro_info_path = "~/.config/retroarch/info"` in the fixture's cfg.
    assert!(
        adapter
            .open(&adapter.installs()[0], "Mupen64Plus-Next.opt")
            .is_ok()
    );
}

#[test]
fn a_config_folder_that_is_relative_is_refused_with_the_setting() {
    let home = Home::from_fixture("retroarch-native");
    replace_config(&home, "rgui_config_directory = \"config\"\n");
    let adapter = native(&home);

    let err = adapter
        .open(&adapter.installs()[0], "Flycast.opt")
        .err()
        .expect("refused");

    assert!(err.to_string().contains("rgui_config_directory"), "{err}");
}

#[test]
fn retroarch_cfg_is_opened_with_its_codec_and_is_never_a_game_file() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let open = adapter
        .open(&adapter.installs()[0], "retroarch.cfg")
        .expect("opened");
    assert_eq!(
        open.codec.get(&key("retroarch.cfg", "video_driver")),
        Ok(Some(Value::String("vulkan".into())))
    );
}

#[test]
fn every_file_of_every_fixture_home_opens_and_renders_byte_for_byte() {
    let check = |adapter: &dyn Adapter, home: &str| {
        for file in [
            "retroarch.cfg",
            "Beetle PSX HW.opt",
            "Flycast.cfg",
            "Flycast.opt",
            "Flycast.rmp",
            "Flycast/Dreamcast Racing.opt",
            "dolphin_emu.opt",
        ] {
            let open = adapter.open(&adapter.installs()[0], file).expect(file);
            assert!(!open.original.is_empty(), "{home}: {file} is there");
            assert_eq!(open.codec.render(), open.original, "{home}: {file}");
        }
        for (game, file) in [
            ("Crazy Taxi", "Flycast.opt"),
            ("Crash Bandicoot", "Beetle PSX HW.cfg"),
        ] {
            let open = adapter
                .open_game(&adapter.installs()[0], game, file)
                .expect(file);
            assert!(!open.original.is_empty(), "{home}: {game} is there");
            assert_eq!(open.codec.render(), open.original, "{home}: {game}");
        }
    };
    let home = Home::from_fixture("retroarch-native");
    check(&native(&home), "native");
    let home = Home::from_fixture("retroarch-flatpak");
    check(&flatpak(&home), "flatpak");
    let home = Home::from_fixture("retroarch-appimage");
    let runtime = support::appimage::StandIn::new().retroarch_release("1.22.2");
    check(&support::retroarch::appimage(&home, runtime).0, "appimage");
}
