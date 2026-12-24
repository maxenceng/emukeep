//! What `merge-discs` puts right of `m3u_merge.py`'s leftovers on every run: media named
//! `Game.png` beside a `Game.m3u/` folder, and merges on systems whose ES-DE list has no `.m3u`.

mod support;

use emukeep_core::import::Kind;
use support::esde::{Rig, gamelist};

const DUCKSTATION: Option<&str> = Some("DuckStation (Standalone)");

/// A psx folder `Game (USA).m3u/` as `m3u_merge.py` left it, with media named `Game (USA).<ext>`.
fn merged_by_the_old_tool() -> Rig {
    let rig = Rig::new();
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
    rig.gamelist("psx", DUCKSTATION, &[("Game (USA).m3u", "Game")]);
    rig.media("psx", "covers", "Game (USA).png");
    rig.media("psx", "videos", "Game (USA).mp4");
    rig
}

#[test]
fn media_named_game_ext_beside_a_folder_is_renamed_game_m3u_ext() {
    let rig = merged_by_the_old_tool();

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    assert_eq!(report.of(Kind::Repaired).count(), 1);
    assert_eq!(
        rig.read("media/psx/covers/Game (USA).m3u.png"),
        "Game (USA).png"
    );
    assert!(rig.exists("media/psx/videos/Game (USA).m3u.mp4"));
    assert!(!rig.exists("media/psx/covers/Game (USA).png"));
}

#[test]
fn a_repair_is_listed_by_a_dry_run_and_not_made() {
    let rig = merged_by_the_old_tool();

    let report = rig.run("", true);

    let repaired: Vec<_> = report.of(Kind::Repaired).collect();
    assert_eq!(repaired.len(), 1);
    assert_eq!(repaired[0].steps.len(), 2);
    assert!(rig.exists("media/psx/covers/Game (USA).png"));
    assert!(!rig.exists("media/psx/covers/Game (USA).m3u.png"));
}

#[test]
fn when_both_names_exist_neither_is_touched_and_the_pair_is_reported() {
    let rig = merged_by_the_old_tool();
    rig.write("media/psx/covers/Game (USA).m3u.png", "the right one");
    std::fs::remove_file(rig.path("media/psx/videos/Game (USA).mp4")).unwrap();

    let report = rig.run("", false);

    assert!(report.succeeded());
    assert_eq!(
        rig.read("media/psx/covers/Game (USA).m3u.png"),
        "the right one"
    );
    assert_eq!(
        rig.read("media/psx/covers/Game (USA).png"),
        "Game (USA).png"
    );
    let pairs: Vec<_> = report.of(Kind::Warning).collect();
    assert_eq!(pairs.len(), 1, "{report:?}");
    assert!(pairs[0].notes[0].contains("both in"), "{:?}", pairs[0]);
    assert_eq!(report.of(Kind::Repaired).count(), 0);
}

#[test]
fn a_pair_in_one_type_does_not_stop_the_repair_of_another() {
    let rig = merged_by_the_old_tool();
    rig.write("media/psx/covers/Game (USA).m3u.png", "the right one");

    let report = rig.run("", false);

    assert!(rig.exists("media/psx/videos/Game (USA).m3u.mp4"));
    assert_eq!(
        rig.read("media/psx/covers/Game (USA).png"),
        "Game (USA).png"
    );
    let repaired: Vec<_> = report.of(Kind::Repaired).collect();
    assert!(repaired[0].notes[0].contains("neither is touched"));
}

#[test]
fn media_of_a_game_that_has_the_name_is_left_to_that_game() {
    let rig = merged_by_the_old_tool();
    rig.rom("psx", "Game (USA).chd");

    rig.run("", false);

    assert!(rig.exists("media/psx/covers/Game (USA).png"));
}

#[test]
fn the_repair_runs_on_a_skipped_system_too() {
    let rig = Rig::new();
    rig.write("roms/ps2/Game (USA).m3u/Game (USA).m3u", "x\n");
    rig.gamelist("ps2", Some("PCSX2 (Standalone)"), &[]);
    rig.media("ps2", "covers", "Game (USA).png");

    let report = rig.run("", false);

    assert!(
        report
            .systems
            .iter()
            .any(|s| s.system == "ps2" && s.skipped.is_some())
    );
    assert!(rig.exists("media/ps2/covers/Game (USA).m3u.png"));
}

/// A 3do folder `Game (USA).m3u/` of two discs, the game list pointing at it, its media named
/// both ways the old tool might have.
fn merged_3do() -> Rig {
    let rig = Rig::new();
    for disc in 1..=2 {
        rig.write(
            &format!("roms/3do/Game (USA).m3u/Game (USA) (Disc {disc}).chd"),
            &format!("disc {disc}"),
        );
    }
    rig.write(
        "roms/3do/Game (USA).m3u/Game (USA).m3u",
        "Game (USA) (Disc 1).chd\nGame (USA) (Disc 2).chd\n",
    );
    rig.gamelist("3do", None, &[("Game (USA).m3u", "Game")]);
    rig.media("3do", "covers", "Game (USA).png");
    rig.media("3do", "videos", "Game (USA).m3u.mp4");
    rig
}

#[test]
fn a_merge_on_a_system_without_m3u_is_split_back_into_discs() {
    let rig = merged_3do();

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    assert_eq!(report.of(Kind::Repaired).count(), 1);
    assert_eq!(rig.read("roms/3do/Game (USA) (Disc 1).chd"), "disc 1");
    assert_eq!(rig.read("roms/3do/Game (USA) (Disc 2).chd"), "disc 2");
    assert!(
        !rig.exists("roms/3do/Game (USA).m3u"),
        "the folder and its playlist are gone"
    );
    assert_eq!(
        rig.read("ES-DE/gamelists/3do/gamelist.xml"),
        gamelist(None, &[("Game (USA) (Disc 1).chd", "Game")])
    );
    assert!(rig.exists("media/3do/covers/Game (USA) (Disc 1).png"));
    assert!(rig.exists("media/3do/videos/Game (USA) (Disc 1).mp4"));
    assert!(!rig.exists("media/3do/covers/Game (USA).png"));
}

#[test]
fn a_split_is_listed_by_a_dry_run_and_not_made() {
    let rig = merged_3do();

    let report = rig.run("", true);

    assert_eq!(report.of(Kind::Repaired).count(), 1);
    assert!(rig.exists("roms/3do/Game (USA).m3u/Game (USA).m3u"));
    assert!(!rig.exists("roms/3do/Game (USA) (Disc 1).chd"));
}

#[test]
fn a_split_into_an_empty_self_closed_list_changes_the_list_not_at_all() {
    let rig = merged_3do();
    rig.gamelist("3do", None, &[]);
    let before = rig.read("ES-DE/gamelists/3do/gamelist.xml");

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    assert!(rig.exists("roms/3do/Game (USA) (Disc 2).chd"));
    assert_eq!(rig.read("ES-DE/gamelists/3do/gamelist.xml"), before);
}

#[test]
fn a_split_that_would_overwrite_a_disc_is_skipped_with_the_reason() {
    let rig = merged_3do();
    rig.write("roms/3do/Game (USA) (Disc 2).chd", "another file");

    let report = rig.run("", false);

    let skipped: Vec<_> = report.of(Kind::Skipped).collect();
    assert_eq!(skipped.len(), 1, "{report:?}");
    assert!(skipped[0].notes[0].contains("already in the system's folder"));
    assert_eq!(rig.read("roms/3do/Game (USA) (Disc 2).chd"), "another file");
    assert!(rig.exists("roms/3do/Game (USA).m3u/Game (USA).m3u"));
}

#[test]
fn a_split_whose_media_would_land_on_a_name_in_use_reports_it_and_leaves_both() {
    let rig = merged_3do();
    rig.media("3do", "covers", "Game (USA) (Disc 1).png");

    let report = rig.run("", false);

    let repaired: Vec<_> = report.of(Kind::Repaired).collect();
    assert!(
        repaired[0]
            .notes
            .iter()
            .any(|n| n.contains("neither is touched")),
        "{repaired:?}"
    );
    assert_eq!(
        rig.read("media/3do/covers/Game (USA).png"),
        "Game (USA).png"
    );
}

#[test]
fn every_folder_of_a_system_without_m3u_is_split_each_from_the_list_the_one_before_left() {
    let rig = Rig::new();
    for game in ["A", "B"] {
        for disc in 1..=2 {
            rig.write(
                &format!("roms/3do/{game}.m3u/{game} (Disc {disc}).chd"),
                &format!("{game} {disc}"),
            );
        }
        rig.write(
            &format!("roms/3do/{game}.m3u/{game}.m3u"),
            &format!("{game} (Disc 1).chd\n{game} (Disc 2).chd\n"),
        );
    }
    rig.gamelist("3do", None, &[("A.m3u", "A"), ("B.m3u", "B")]);

    let report = rig.run("", false);

    assert!(report.succeeded(), "{report:?}");
    assert_eq!(report.of(Kind::Repaired).count(), 2, "{report:?}");
    assert!(!rig.exists("roms/3do/A.m3u") && !rig.exists("roms/3do/B.m3u"));
    assert_eq!(
        rig.read("ES-DE/gamelists/3do/gamelist.xml"),
        gamelist(None, &[("A (Disc 1).chd", "A"), ("B (Disc 1).chd", "B")]),
        "the second split keeps the first one's edit"
    );
}

#[test]
fn a_split_waits_while_the_systems_emulator_runs() {
    let rig = merged_3do();

    let report = rig.run_with(
        "",
        false,
        false,
        &support::esde::Running(Some(vec!["retroarch"])),
        &|| false,
    );

    let skipped: Vec<_> = report.of(Kind::Skipped).collect();
    assert_eq!(skipped.len(), 1, "{report:?}");
    assert!(
        skipped[0].notes[0].contains("retroarch is running"),
        "{skipped:?}"
    );
    assert!(rig.exists("roms/3do/Game (USA).m3u/Game (USA).m3u"));
    assert!(!rig.exists("roms/3do/Game (USA) (Disc 1).chd"));
}
