//! `merge-discs` on fixture homes: which systems merge, how discs group, what a merged set looks
//! like on disk, in the game list and in the media.

mod support;

use emukeep_core::import::Kind;
use support::esde::{Rig, gamelist};

const NO_INTENT: &str = "";
const DUCKSTATION: Option<&str> = Some("DuckStation (Standalone)");

/// A psx home with Chrono Cross as two discs, a game list and media, started with DuckStation.
fn chrono() -> Rig {
    let rig = Rig::new();
    rig.rom("psx", "Chrono Cross (USA) (Disc 1).chd");
    rig.rom("psx", "Chrono Cross (USA) (Disc 2).chd");
    rig.rom("psx", "Crash Bandicoot (USA).chd");
    rig.gamelist(
        "psx",
        DUCKSTATION,
        &[
            ("Chrono Cross (USA) (Disc 1).chd", "Chrono Cross (Disc 1)"),
            ("Chrono Cross (USA) (Disc 2).chd", "Chrono Cross (Disc 2)"),
            ("Crash Bandicoot (USA).chd", "Crash Bandicoot"),
        ],
    );
    rig.media("psx", "covers", "Chrono Cross (USA) (Disc 1).png");
    rig.media("psx", "covers", "Chrono Cross (USA) (Disc 2).png");
    rig.media("psx", "videos", "Chrono Cross (USA) (Disc 1).mp4");
    rig.media("psx", "covers", "Crash Bandicoot (USA).png");
    rig
}

#[test]
fn two_discs_become_a_folder_with_a_playlist_a_game_and_media() {
    let rig = chrono();
    let untouched = rig.read("roms/psx/Crash Bandicoot (USA).chd");

    let report = rig.run(NO_INTENT, false);

    assert!(report.succeeded(), "{report:?}");
    let merged: Vec<_> = report.of(Kind::Merged).collect();
    assert_eq!(merged.len(), 1, "{report:?}");
    let folder = "roms/psx/Chrono Cross (USA).m3u";
    assert_eq!(
        rig.read(&format!("{folder}/Chrono Cross (USA).m3u")),
        "Chrono Cross (USA) (Disc 1).chd\nChrono Cross (USA) (Disc 2).chd\n"
    );
    assert!(rig.exists(&format!("{folder}/Chrono Cross (USA) (Disc 1).chd")));
    assert!(rig.exists(&format!("{folder}/Chrono Cross (USA) (Disc 2).chd")));
    assert!(!rig.exists("roms/psx/Chrono Cross (USA) (Disc 1).chd"));
    assert_eq!(rig.read("roms/psx/Crash Bandicoot (USA).chd"), untouched);
    // The game list: disc 1's game is the folder's, disc 2's is gone, every other byte stays.
    assert_eq!(
        rig.read("ES-DE/gamelists/psx/gamelist.xml"),
        gamelist(
            DUCKSTATION,
            &[
                ("Chrono Cross (USA).m3u", "Chrono Cross"),
                ("Crash Bandicoot (USA).chd", "Crash Bandicoot"),
            ]
        )
        .replace(
            "About Chrono Cross</desc>",
            "About Chrono Cross (Disc 1)</desc>"
        )
    );
    // The media of disc 1 take the folder's name, disc 2's is left.
    assert!(rig.exists("media/psx/covers/Chrono Cross (USA).m3u.png"));
    assert!(rig.exists("media/psx/videos/Chrono Cross (USA).m3u.mp4"));
    assert!(!rig.exists("media/psx/covers/Chrono Cross (USA) (Disc 1).png"));
    assert!(rig.exists("media/psx/covers/Chrono Cross (USA) (Disc 2).png"));
    assert!(rig.exists("media/psx/covers/Crash Bandicoot (USA).png"));
}

#[test]
fn a_dry_run_lists_the_merge_and_writes_nothing() {
    let rig = chrono();
    let before = rig.read("ES-DE/gamelists/psx/gamelist.xml");

    let report = rig.run(NO_INTENT, true);

    let merged: Vec<_> = report.of(Kind::Merged).collect();
    assert_eq!(merged.len(), 1);
    assert!(
        merged[0]
            .steps
            .iter()
            .any(|step| step.contains("Chrono Cross (USA).m3u"))
    );
    assert!(rig.exists("roms/psx/Chrono Cross (USA) (Disc 1).chd"));
    assert!(!rig.exists("roms/psx/Chrono Cross (USA).m3u"));
    assert_eq!(rig.read("ES-DE/gamelists/psx/gamelist.xml"), before);
    assert!(rig.exists("media/psx/covers/Chrono Cross (USA) (Disc 1).png"));
}

fn skipped<'a>(report: &'a emukeep_core::import::Report, system: &str) -> &'a str {
    report
        .systems
        .iter()
        .find(|s| s.system == system)
        .and_then(|s| s.skipped.as_deref())
        .unwrap_or_else(|| panic!("{system} is not skipped: {report:?}"))
}

#[test]
fn systems_whose_list_has_no_m3u_are_skipped_with_the_reason_and_left_alone() {
    let rig = Rig::new();
    for system in ["3do", "neogeocd"] {
        rig.rom(system, "Game (Disc 1).chd");
        rig.rom(system, "Game (Disc 2).chd");
    }

    let report = rig.run(NO_INTENT, false);

    assert!(report.succeeded());
    for system in ["3do", "neogeocd"] {
        assert!(skipped(&report, system).contains("has no .m3u"), "{system}");
        assert!(rig.exists(&format!("roms/{system}/Game (Disc 1).chd")));
        assert!(!rig.exists(&format!("roms/{system}/Game.m3u")));
    }
}

#[test]
fn an_emulator_that_does_not_read_m3u_or_that_emukeep_does_not_know_is_skipped() {
    let rig = Rig::new();
    for (system, label) in [
        ("ps2", "PCSX2 (Standalone)"),
        ("dreamcast", "Flycast (Standalone)"),
        ("saturn", "YabaSanshiro"),
        ("megadrive", "ares (Standalone)"),
    ] {
        rig.rom(system, "Game (Disc 1).chd");
        rig.rom(system, "Game (Disc 2).chd");
        rig.gamelist(system, Some(label), &[]);
    }

    let report = rig.run(NO_INTENT, false);

    assert!(report.succeeded());
    assert_eq!(
        skipped(&report, "ps2"),
        "PCSX2 (Standalone) does not read .m3u playlists"
    );
    assert_eq!(
        skipped(&report, "dreamcast"),
        "Flycast (Standalone) does not read .m3u playlists"
    );
    assert_eq!(
        skipped(&report, "saturn"),
        "YabaSanshiro does not read .m3u playlists"
    );
    assert_eq!(
        skipped(&report, "megadrive"),
        "emukeep does not know whether ares (Standalone) reads .m3u playlists"
    );
    for system in ["ps2", "dreamcast", "saturn", "megadrive"] {
        assert!(
            rig.exists(&format!("roms/{system}/Game (Disc 1).chd")),
            "{system}"
        );
    }
}

#[test]
fn a_command_that_names_emukeep_launch_resolves_to_its_target() {
    let rig = Rig::new();
    rig.write(
        "ES-DE/custom_systems/es_systems.xml",
        "<systemList>\n<system>\n<name>psx</name>\n<path>%ROMPATH%/psx</path>\n<extension>.chd .m3u</extension>\n<command label=\"PCSX2 here\">emukeep launch pcsx2 -- %ROM%</command>\n<command label=\"Mine\">emukeep launch duckstation -- %ROM%</command>\n</system>\n</systemList>\n",
    );
    rig.rom("psx", "Game (Disc 1).chd");
    rig.rom("psx", "Game (Disc 2).chd");

    let skipped_first = rig.run(NO_INTENT, false);
    assert!(skipped(&skipped_first, "psx").contains("PCSX2 here does not read"));

    rig.gamelist("psx", Some("Mine"), &[]);
    let merged = rig.run(NO_INTENT, false);
    assert_eq!(merged.of(Kind::Merged).count(), 1, "{merged:?}");
}

#[test]
fn discs_with_different_subtitles_are_an_uncertain_set_and_the_run_still_succeeds() {
    let rig = Rig::new();
    rig.rom(
        "psx",
        "Armored Core - Nexus (Japan) (Disc 1) (Evolution).chd",
    );
    rig.rom(
        "psx",
        "Armored Core - Nexus (Japan) (Disc 2) (Revolution).chd",
    );
    rig.gamelist("psx", DUCKSTATION, &[]);

    let report = rig.run(NO_INTENT, false);

    assert!(report.succeeded());
    let uncertain: Vec<_> = report.of(Kind::Uncertain).collect();
    assert_eq!(uncertain.len(), 1);
    assert!(
        uncertain[0]
            .notes
            .iter()
            .any(|n| n.contains("different tags after the disc tag"))
    );
    assert!(
        uncertain[0]
            .notes
            .iter()
            .any(|n| n.contains("[multidisc.groups.psx]"))
    );
    assert_eq!(report.of(Kind::Merged).count(), 0);
    assert!(rig.exists("roms/psx/Armored Core - Nexus (Japan) (Disc 1) (Evolution).chd"));
}

#[test]
fn a_gap_and_a_missing_first_disc_are_uncertain_and_exactly_two_discs_are_enough() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    rig.rom("psx", "Gap (USA) (Disc 1).chd");
    rig.rom("psx", "Gap (USA) (Disc 3).chd");
    rig.rom("psx", "NoFirst (USA) (Disc 2).chd");
    rig.rom("psx", "NoFirst (USA) (Disc 3).chd");
    rig.rom("psx", "Pair (USA) (Disc 1).chd");
    rig.rom("psx", "Pair (USA) (Disc 2).chd");
    rig.rom("psx", "Letters (Japan) (Disc A).chd");
    rig.rom("psx", "Letters (Japan) (Disc B).chd");

    let report = rig.run(NO_INTENT, false);

    let uncertain: Vec<String> = report
        .of(Kind::Uncertain)
        .map(|o| o.title.clone())
        .collect();
    assert_eq!(uncertain, ["Gap (USA)", "NoFirst (USA)"]);
    let merged: Vec<String> = report.of(Kind::Merged).map(|o| o.title.clone()).collect();
    assert_eq!(
        merged,
        ["Letters (Japan) (2 discs)", "Pair (USA) (2 discs)"]
    );
    assert!(rig.exists("roms/psx/Gap (USA) (Disc 3).chd"));
    assert!(rig.exists("roms/psx/Letters (Japan).m3u/Letters (Japan) (Disc A).chd"));
}

#[test]
fn a_set_the_intent_lists_merges_in_the_order_listed_and_a_missing_file_is_a_warning() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    rig.rom(
        "psx",
        "Armored Core - Nexus (Japan) (Disc 1) (Evolution).chd",
    );
    rig.rom(
        "psx",
        "Armored Core - Nexus (Japan) (Disc 2) (Revolution).chd",
    );
    let intent = "[multidisc.groups.psx]\n\"Armored Core - Nexus\" = [\"Armored Core - Nexus (Japan) (Disc 2) (Revolution).chd\", \"Armored Core - Nexus (Japan) (Disc 1) (Evolution).chd\", \"gone.chd\"]\n";

    let report = rig.run(intent, false);

    assert!(
        report.succeeded(),
        "a file found nowhere is a warning: {report:?}"
    );
    assert_eq!(report.of(Kind::Uncertain).count(), 0);
    let warnings: Vec<_> = report.of(Kind::Warning).collect();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].notes[0].contains("gone.chd"));
    assert_eq!(
        rig.read("roms/psx/Armored Core - Nexus.m3u/Armored Core - Nexus.m3u"),
        "Armored Core - Nexus (Japan) (Disc 2) (Revolution).chd\nArmored Core - Nexus (Japan) (Disc 1) (Evolution).chd\n"
    );
}

#[test]
fn archives_are_never_merged() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    rig.rom("psx", "Zipped (USA) (Disc 1).zip");
    rig.rom("psx", "Zipped (USA) (Disc 2).zip");
    rig.rom("psx", "Sevenz (USA) (Disc 1).7z");
    rig.rom("psx", "Sevenz (USA) (Disc 2).7z");

    let report = rig.run(NO_INTENT, false);

    assert_eq!(report.of(Kind::Merged).count(), 0);
    assert!(rig.exists("roms/psx/Zipped (USA) (Disc 1).zip"));
    assert!(rig.exists("roms/psx/Sevenz (USA) (Disc 2).7z"));
}

fn sheets(rig: &Rig, game: &str, discs: u8) {
    for disc in 1..=discs {
        let stem = format!("{game} (Disc {disc})");
        rig.write(
            &format!("roms/psx/{stem}.cue"),
            &format!("FILE \"{stem} (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"{stem} (Track 2).bin\" BINARY\n"),
        );
        rig.rom("psx", &format!("{stem} (Track 1).bin"));
        rig.rom("psx", &format!("{stem} (Track 2).bin"));
    }
}

#[test]
fn a_cue_moves_with_its_tracks_and_the_playlist_lists_the_sheet() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    sheets(&rig, "Game (USA)", 2);

    let report = rig.run(NO_INTENT, false);

    assert_eq!(report.of(Kind::Merged).count(), 1, "{report:?}");
    let folder = "roms/psx/Game (USA).m3u";
    assert_eq!(
        rig.read(&format!("{folder}/Game (USA).m3u")),
        "Game (USA) (Disc 1).cue\nGame (USA) (Disc 2).cue\n"
    );
    for disc in 1..=2 {
        for file in ["cue", "(Track 1).bin", "(Track 2).bin"] {
            let name = if file == "cue" {
                format!("Game (USA) (Disc {disc}).cue")
            } else {
                format!("Game (USA) (Disc {disc}) {file}")
            };
            assert!(rig.exists(&format!("{folder}/{name}")), "{name}");
            assert!(!rig.exists(&format!("roms/psx/{name}")), "{name} moved");
        }
    }
}

#[test]
fn a_sheet_naming_a_missing_track_skips_its_set_with_the_reason_and_moves_nothing() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    sheets(&rig, "Game (USA)", 2);
    std::fs::remove_file(rig.path("roms/psx/Game (USA) (Disc 2) (Track 2).bin")).unwrap();

    let report = rig.run(NO_INTENT, false);

    assert!(report.succeeded());
    let skipped: Vec<_> = report.of(Kind::Skipped).collect();
    assert_eq!(skipped.len(), 1, "{report:?}");
    assert!(
        skipped[0].notes[0].contains("Game (USA) (Disc 2) (Track 2).bin"),
        "{:?}",
        skipped[0]
    );
    assert!(rig.exists("roms/psx/Game (USA) (Disc 1).cue"));
    assert!(!rig.exists("roms/psx/Game (USA).m3u"));
}

#[test]
fn a_disc_added_later_is_moved_into_the_folder_the_playlist_rewritten_and_its_game_removed() {
    let rig = Rig::new();
    rig.gamelist(
        "psx",
        DUCKSTATION,
        &[
            ("Game (USA).m3u", "Game"),
            ("Game (USA) (Disc 3).chd", "Game (Disc 3)"),
        ],
    );
    for disc in 1..=2 {
        rig.write(
            &format!("roms/psx/Game (USA).m3u/Game (USA) (Disc {disc}).chd"),
            "disc",
        );
    }
    rig.write(
        "roms/psx/Game (USA).m3u/Game (USA).m3u",
        "Game (USA) (Disc 1).chd\nGame (USA) (Disc 2).chd\n",
    );
    rig.rom("psx", "Game (USA) (Disc 3).chd");

    let report = rig.run(NO_INTENT, false);

    assert_eq!(report.of(Kind::Extended).count(), 1, "{report:?}");
    assert_eq!(
        rig.read("roms/psx/Game (USA).m3u/Game (USA).m3u"),
        "Game (USA) (Disc 1).chd\nGame (USA) (Disc 2).chd\nGame (USA) (Disc 3).chd\n"
    );
    assert!(rig.exists("roms/psx/Game (USA).m3u/Game (USA) (Disc 3).chd"));
    assert!(!rig.exists("roms/psx/Game (USA) (Disc 3).chd"));
    assert_eq!(
        rig.read("ES-DE/gamelists/psx/gamelist.xml"),
        gamelist(DUCKSTATION, &[("Game (USA).m3u", "Game")])
    );
}

#[test]
fn a_disc_that_leaves_a_gap_beside_an_existing_folder_is_not_moved_in() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    for disc in 1..=2 {
        rig.write(
            &format!("roms/psx/Game (USA).m3u/Game (USA) (Disc {disc}).chd"),
            "d",
        );
    }
    rig.write(
        "roms/psx/Game (USA).m3u/Game (USA).m3u",
        "Game (USA) (Disc 1).chd\nGame (USA) (Disc 2).chd\n",
    );
    rig.rom("psx", "Game (USA) (Disc 4).chd");

    let report = rig.run(NO_INTENT, false);

    assert_eq!(report.of(Kind::Uncertain).count(), 1, "{report:?}");
    assert!(rig.exists("roms/psx/Game (USA) (Disc 4).chd"));
}

#[test]
fn a_game_with_its_own_emulator_that_does_not_read_m3u_is_skipped_alone() {
    let rig = Rig::new();
    rig.rom("psx", "A (USA) (Disc 1).chd");
    rig.rom("psx", "A (USA) (Disc 2).chd");
    rig.rom("psx", "B (USA) (Disc 1).chd");
    rig.rom("psx", "B (USA) (Disc 2).chd");
    let mut list = gamelist(
        DUCKSTATION,
        &[("A (USA) (Disc 1).chd", "A"), ("B (USA) (Disc 1).chd", "B")],
    );
    list = list.replacen(
        "<desc>About A</desc>",
        "<desc>About A</desc>\n\t\t<altemulator>PCSX2 (Standalone)</altemulator>",
        1,
    );
    rig.write("ES-DE/gamelists/psx/gamelist.xml", &list);

    let report = rig.run(NO_INTENT, false);

    let merged: Vec<_> = report.of(Kind::Merged).map(|o| o.title.clone()).collect();
    assert_eq!(merged, ["B (USA) (2 discs)"]);
    assert_eq!(report.of(Kind::Skipped).count(), 1);
}

#[test]
fn another_systems_game_list_stays_byte_identical() {
    let rig = chrono();
    rig.rom("snes", "Zelda (USA).sfc");
    rig.gamelist("snes", None, &[("Zelda (USA).sfc", "Zelda")]);
    let before = rig.read("ES-DE/gamelists/snes/gamelist.xml");

    rig.run(NO_INTENT, false);

    assert_eq!(rig.read("ES-DE/gamelists/snes/gamelist.xml"), before);
}

#[test]
fn an_intent_group_of_archives_is_skipped_and_never_merged() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    rig.rom("psx", "Zipped (USA) (Disc 1).zip");
    rig.rom("psx", "Zipped (USA) (Disc 2).zip");
    let intent = "[multidisc.groups.psx]\n\"Zipped (USA)\" = [\"Zipped (USA) (Disc 1).zip\", \"Zipped (USA) (Disc 2).zip\"]\n";

    let report = rig.run(intent, false);

    assert_eq!(report.of(Kind::Merged).count(), 0, "{report:?}");
    assert!(
        report
            .of(Kind::Skipped)
            .any(|o| o.title == "Zipped (USA)" && o.notes[0].contains("an archive")),
        "{report:?}"
    );
    assert!(rig.exists("roms/psx/Zipped (USA) (Disc 1).zip"));
    assert!(!rig.exists("roms/psx/Zipped (USA).m3u"));
}

#[test]
fn an_intent_group_naming_a_sheets_track_is_skipped_so_the_track_stays_with_its_sheet() {
    let rig = Rig::new();
    rig.gamelist("psx", DUCKSTATION, &[]);
    for disc in 1..=2 {
        rig.write(
            &format!("roms/psx/G (Disc {disc}).cue"),
            &format!("FILE \"G (Disc {disc}).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n"),
        );
        rig.rom("psx", &format!("G (Disc {disc}).bin"));
    }
    let intent = "[multidisc.groups.psx]\nG = [\"G (Disc 1).bin\", \"G (Disc 2).bin\"]\n";

    let report = rig.run(intent, false);

    assert!(
        report
            .of(Kind::Skipped)
            .any(|o| o.title == "G" && o.notes[0].contains("a track of G (Disc 1).cue")),
        "{report:?}"
    );
    // The sheets are a set by their own names, so they merge, each with its track.
    for disc in 1..=2 {
        assert!(rig.exists(&format!("roms/psx/G.m3u/G (Disc {disc}).cue")));
        assert!(rig.exists(&format!("roms/psx/G.m3u/G (Disc {disc}).bin")));
    }
    assert_eq!(
        rig.read("roms/psx/G.m3u/G.m3u"),
        "G (Disc 1).cue\nG (Disc 2).cue\n"
    );
}
