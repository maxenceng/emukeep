//! What a merge does to the files emulators name after the content: RetroArch's saves, states and
//! overrides are renamed to the playlist's name after a backup copy; DuckStation's and Dolphin's
//! are not touched, and Dolphin's disc switch is a setting to add, never written.

mod support;

use emukeep_core::import::Kind;
use support::esde::{Rig, retroarch};

/// Two psx discs started with the default emulator, which is the Beetle PSX core of RetroArch.
fn with_retroarch(cfg: &str) -> Rig {
    let rig = Rig::new();
    rig.rom("psx", "Game (USA) (Disc 1).chd");
    rig.rom("psx", "Game (USA) (Disc 2).chd");
    retroarch(&rig, cfg);
    rig
}

#[test]
fn saves_states_and_overrides_of_disc_1_take_the_playlists_name_after_a_backup() {
    let rig = with_retroarch("");
    rig.write("saves/Game (USA) (Disc 1).srm", "save");
    rig.write("saves/Game (USA) (Disc 1).state1", "state");
    rig.write("saves/Game (USA) (Disc 2).srm", "disc 2 save");
    rig.write(
        ".config/retroarch/config/Beetle PSX/Game (USA) (Disc 1).cfg",
        "override",
    );

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    // Content is in the set's folder, so with no sorting the saves are there too.
    assert_eq!(rig.read("saves/Game (USA).srm"), "save");
    assert_eq!(rig.read("saves/Game (USA).state1"), "state");
    assert_eq!(
        rig.read(".config/retroarch/config/Beetle PSX/Game (USA).cfg"),
        "override"
    );
    assert!(!rig.exists("saves/Game (USA) (Disc 1).srm"));
    assert_eq!(
        rig.read("saves/Game (USA) (Disc 2).srm"),
        "disc 2 save",
        "another disc's save stays"
    );
    assert_eq!(
        rig.read("backups/psx/saves/Game (USA) (Disc 1).srm"),
        "save"
    );
    assert_eq!(
        rig.read("backups/psx/overrides/Game (USA) (Disc 1).cfg"),
        "override"
    );
}

#[test]
fn saves_kept_beside_the_content_are_renamed_and_the_discs_are_never_taken_for_saves() {
    let rig = with_retroarch(
        "savefiles_in_content_dir = \"true\"\nsavestates_in_content_dir = \"true\"\n",
    );
    rig.write("roms/psx/Game (USA) (Disc 1).srm", "save");

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    assert_eq!(
        rig.read("roms/psx/Game (USA).m3u/Game (USA) (Disc 1).chd"),
        "Game (USA) (Disc 1).chd",
        "the disc is in the set's folder under its own name"
    );
    assert_eq!(rig.read("roms/psx/Game (USA).m3u/Game (USA).srm"), "save");
    assert!(!rig.exists("roms/psx/Game (USA).m3u/Game (USA).chd"));
    assert!(!rig.exists("backups/psx/saves/Game (USA) (Disc 1).chd"));
    let merged: Vec<_> = report.of(Kind::Merged).collect();
    assert!(
        !merged[0].notes.iter().any(|n| n.contains("other discs")),
        "the other discs are no saves: {merged:?}"
    );
}

#[test]
fn a_save_whose_new_name_is_taken_is_never_overwritten_and_is_reported() {
    let rig = with_retroarch("");
    rig.write("saves/Game (USA) (Disc 1).srm", "old save");
    rig.write("saves/Game (USA).srm", "already there");
    rig.write("saves/Game (USA) (Disc 1).state", "state");

    let report = rig.run("", false);

    assert!(report.succeeded());
    assert_eq!(rig.read("saves/Game (USA).srm"), "already there");
    assert_eq!(rig.read("saves/Game (USA) (Disc 1).srm"), "old save");
    assert_eq!(
        rig.read("saves/Game (USA).state"),
        "state",
        "the others are renamed"
    );
    let merged: Vec<_> = report.of(Kind::Merged).collect();
    assert!(
        merged[0]
            .notes
            .iter()
            .any(|n| n.contains("Game (USA).srm already exists")),
        "{merged:?}"
    );
}

#[test]
fn sorting_by_content_and_core_moves_the_saves_to_the_new_content_folders_name() {
    let rig = with_retroarch(
        "sort_savefiles_by_content_enable = \"true\"\nsort_savefiles_enable = \"true\"\n",
    );
    rig.write("saves/psx/Beetle PSX/Game (USA) (Disc 1).srm", "save");

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    assert_eq!(
        rig.read("saves/Game (USA).m3u/Beetle PSX/Game (USA).srm"),
        "save"
    );
    assert!(!rig.exists("saves/psx/Beetle PSX/Game (USA) (Disc 1).srm"));
}

#[test]
fn a_dry_run_lists_the_save_renames_and_writes_nothing() {
    let rig = with_retroarch("");
    rig.write("saves/Game (USA) (Disc 1).srm", "save");

    let report = rig.run("", true);

    let merged: Vec<_> = report.of(Kind::Merged).collect();
    assert!(
        merged[0].steps.iter().any(|s| s.contains("Game (USA).srm")),
        "{merged:?}"
    );
    assert!(rig.exists("saves/Game (USA) (Disc 1).srm"));
    assert!(!rig.exists("backups"));
}

#[test]
fn saves_of_a_system_started_with_duckstation_are_not_touched() {
    let rig = Rig::new();
    rig.rom("psx", "Game (USA) (Disc 1).chd");
    rig.rom("psx", "Game (USA) (Disc 2).chd");
    rig.gamelist("psx", Some("DuckStation (Standalone)"), &[]);
    retroarch(&rig, "");
    rig.write("saves/Game (USA) (Disc 1).srm", "save");
    rig.write(
        ".local/share/duckstation/memcards/Game (USA) (Disc 1)_1.mcd",
        "card",
    );

    let report = rig.run("", false);

    assert_eq!(report.of(Kind::Merged).count(), 1);
    assert_eq!(rig.read("saves/Game (USA) (Disc 1).srm"), "save");
    assert_eq!(
        rig.read(".local/share/duckstation/memcards/Game (USA) (Disc 1)_1.mcd"),
        "card"
    );
    assert!(!rig.exists("backups"));
}

const DOLPHIN_GC: &str = "Dolphin (Standalone)";

fn gamecube() -> Rig {
    let rig = Rig::new();
    rig.rom("gc", "Game (USA) (Disc 1).iso");
    rig.rom("gc", "Game (USA) (Disc 2).iso");
    rig.gamelist("gc", Some(DOLPHIN_GC), &[]);
    rig.write(
        ".config/dolphin-emu/Dolphin.ini",
        "[Core]\nAutoDiscChange = False\n",
    );
    rig
}

#[test]
fn merging_a_gamecube_set_warns_and_names_the_entry_when_the_intent_does_not_set_the_switch() {
    let rig = gamecube();
    let before = rig.read(".config/dolphin-emu/Dolphin.ini");

    let report = rig.run("", false);

    assert_eq!(report.of(Kind::Merged).count(), 1);
    let warnings: Vec<_> = report.of(Kind::Warning).collect();
    assert_eq!(warnings.len(), 1, "{report:?}");
    assert!(warnings[0].notes[0].contains("AutoDiscChange = true"));
    assert!(warnings[0].notes[0].contains("Dolphin.ini"));
    assert_eq!(
        rig.read(".config/dolphin-emu/Dolphin.ini"),
        before,
        "emulator config is never written"
    );
}

#[test]
fn no_warning_when_the_intent_sets_the_switch() {
    let rig = gamecube();
    let dolphin = "[\"Dolphin.ini\".Core]\nAutoDiscChange = true\n";

    let report = rig.run_files(
        &[("emukeep.toml", ""), ("emulators/dolphin.toml", dolphin)],
        false,
        false,
        &support::esde::Running(Some(Vec::new())),
        &|| false,
    );

    assert_eq!(report.of(Kind::Merged).count(), 1);
    assert_eq!(report.of(Kind::Warning).count(), 0, "{report:?}");
}
