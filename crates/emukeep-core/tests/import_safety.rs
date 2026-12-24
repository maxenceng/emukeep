//! What `merge-discs` refuses, what it skips, and what it puts back: ES-DE running, a process list
//! that cannot be read, an emulator running, a failure or an interruption partway through a set.

mod support;

use std::cell::Cell;

use emukeep_core::import::Kind;
use emukeep_testkit::{close_folder, reopen_folder};
use support::esde::{Rig, Running, gamelist};

const DUCKSTATION: Option<&str> = Some("DuckStation (Standalone)");

fn two_discs(rig: &Rig, game: &str) {
    rig.rom("psx", &format!("{game} (USA) (Disc 1).chd"));
    rig.rom("psx", &format!("{game} (USA) (Disc 2).chd"));
}

fn run(rig: &Rig, processes: &Running, force: bool) -> emukeep_core::import::Report {
    rig.run_with("", false, force, processes, &|| false)
}

#[test]
fn a_run_while_es_de_runs_is_refused_and_changes_nothing() {
    let rig = Rig::new();
    two_discs(&rig, "Game");
    rig.gamelist("psx", DUCKSTATION, &[]);

    for name in ["es-de", "ES-DE.AppImage"] {
        let report = run(&rig, &Running(Some(vec![name])), false);

        assert!(!report.succeeded());
        let why = report.refusal.as_deref().expect("a refusal");
        assert!(why.contains("ES-DE is running"), "{why}");
        assert!(rig.exists("roms/psx/Game (USA) (Disc 1).chd"));
    }
}

#[test]
fn a_process_list_that_cannot_be_read_refuses_unless_forced_and_a_running_es_de_is_refused_even_so()
{
    let rig = Rig::new();
    two_discs(&rig, "Game");
    rig.gamelist("psx", DUCKSTATION, &[]);

    let refused = run(&rig, &Running(None), false);
    assert!(
        refused
            .refusal
            .as_deref()
            .unwrap_or_default()
            .contains("--force"),
        "{refused:?}"
    );
    assert!(rig.exists("roms/psx/Game (USA) (Disc 1).chd"));

    let forced = run(&rig, &Running(None), true);
    assert!(forced.succeeded(), "{forced:?}");
    assert!(rig.exists("roms/psx/Game (USA).m3u/Game (USA).m3u"));

    let rig = Rig::new();
    two_discs(&rig, "Game");
    let running = run(&rig, &Running(Some(vec!["es-de"])), true);
    assert!(
        running.refusal.is_some(),
        "force does not vouch for what is known to run"
    );
}

#[test]
fn es_de_or_its_rom_folder_missing_is_a_refusal() {
    let empty = tempfile::tempdir().expect("temp dir");
    let rig = Rig::new();
    std::fs::remove_dir_all(rig.path("ES-DE")).unwrap();
    let no_esde = run(&rig, &Running(Some(Vec::new())), false);
    assert!(
        no_esde
            .refusal
            .as_deref()
            .unwrap_or_default()
            .contains("ES-DE was not found"),
        "{no_esde:?}"
    );
    assert!(!no_esde.succeeded());
    drop(empty);

    let rig = Rig::new();
    std::fs::remove_dir_all(rig.path("roms")).unwrap();
    let no_roms = run(&rig, &Running(Some(Vec::new())), false);
    assert!(
        no_roms
            .refusal
            .as_deref()
            .unwrap_or_default()
            .contains("ROM folder"),
        "{no_roms:?}"
    );
    assert!(!no_roms.succeeded());
}

#[test]
fn a_set_whose_active_emulator_runs_is_skipped_with_the_reason_and_the_others_are_merged() {
    let rig = Rig::new();
    two_discs(&rig, "Game");
    rig.rom("saturn", "Other (USA) (Disc 1).chd");
    rig.rom("saturn", "Other (USA) (Disc 2).chd");
    rig.gamelist("psx", DUCKSTATION, &[]);
    rig.gamelist("saturn", Some("Beetle Saturn"), &[]);

    let report = run(&rig, &Running(Some(vec!["duckstation-qt"])), false);

    let skipped: Vec<_> = report.of(Kind::Skipped).collect();
    assert_eq!(skipped.len(), 1, "{report:?}");
    assert!(
        skipped[0].notes[0].contains("duckstation is running"),
        "{skipped:?}"
    );
    assert!(rig.exists("roms/psx/Game (USA) (Disc 1).chd"));
    assert!(rig.exists("roms/saturn/Other (USA).m3u/Other (USA).m3u"));
    assert!(report.succeeded(), "a skipped set does not fail the run");
}

/// Two sets in psx; the second has media in a folder that is then made unwritable, so its last
/// step fails after the files moved.
fn failing_second_set() -> Rig {
    let rig = Rig::new();
    two_discs(&rig, "Alpha");
    two_discs(&rig, "Beta");
    rig.gamelist(
        "psx",
        DUCKSTATION,
        &[
            ("Alpha (USA) (Disc 1).chd", "Alpha (Disc 1)"),
            ("Alpha (USA) (Disc 2).chd", "Alpha (Disc 2)"),
            ("Beta (USA) (Disc 1).chd", "Beta (Disc 1)"),
            ("Beta (USA) (Disc 2).chd", "Beta (Disc 2)"),
        ],
    );
    rig.media("psx", "covers", "Beta (USA) (Disc 1).png");
    rig
}

#[test]
fn a_failure_partway_puts_that_set_back_whole_and_the_set_done_before_it_stays_done() {
    let rig = failing_second_set();
    let list = rig.read("ES-DE/gamelists/psx/gamelist.xml");
    close_folder(&rig.path("media/psx/covers"));

    let report = run(&rig, &Running(Some(Vec::new())), false);
    reopen_folder(&rig.path("media/psx/covers"));

    assert!(!report.succeeded(), "a set put back is a failure");
    let put_back: Vec<_> = report.of(Kind::PutBack).collect();
    assert_eq!(put_back.len(), 1, "{report:?}");
    assert!(put_back[0].title.starts_with("Beta"));
    // Beta is as it was: files, media and the game list's games for it.
    assert!(rig.exists("roms/psx/Beta (USA) (Disc 1).chd"));
    assert!(rig.exists("roms/psx/Beta (USA) (Disc 2).chd"));
    assert!(!rig.exists("roms/psx/Beta (USA).m3u"));
    assert!(rig.exists("media/psx/covers/Beta (USA) (Disc 1).png"));
    let list_now = rig.read("ES-DE/gamelists/psx/gamelist.xml");
    assert!(
        list_now.contains("Beta (USA) (Disc 2).chd"),
        "Beta's games are back"
    );
    assert!(list_now.contains("<path>./Beta (USA) (Disc 1).chd</path>"));
    // Alpha, done before, stays done.
    assert!(rig.exists("roms/psx/Alpha (USA).m3u/Alpha (USA).m3u"));
    assert!(list_now.contains("<path>./Alpha (USA).m3u</path>"));
    assert!(!list_now.contains("Alpha (USA) (Disc 2).chd"));
    assert_ne!(list_now, list);
    assert_eq!(
        list_now,
        gamelist(
            DUCKSTATION,
            &[
                ("Alpha (USA).m3u", "Alpha"),
                ("Beta (USA) (Disc 1).chd", "Beta (Disc 1)"),
                ("Beta (USA) (Disc 2).chd", "Beta (Disc 2)"),
            ]
        )
        .replace("About Alpha</desc>", "About Alpha (Disc 1)</desc>"),
        "the list holds Alpha merged and Beta as it was, byte for byte"
    );
}

#[test]
fn an_interruption_puts_the_set_it_is_in_back_and_starts_no_other() {
    let rig = failing_second_set();
    let list = rig.read("ES-DE/gamelists/psx/gamelist.xml");
    // Asked once for the system, once before the first set, then before each step: it fires after
    // a few steps of the first set.
    let calls = Cell::new(0);
    let interrupted = || {
        calls.set(calls.get() + 1);
        calls.get() > 6
    };

    let report = rig.run_with("", false, false, &Running(Some(Vec::new())), &interrupted);

    assert!(!report.succeeded());
    let put_back: Vec<_> = report.of(Kind::PutBack).collect();
    assert_eq!(put_back.len(), 1, "{report:?}");
    assert!(put_back[0].notes.iter().any(|n| n.contains("interrupted")));
    assert!(rig.exists("roms/psx/Alpha (USA) (Disc 1).chd"));
    assert!(!rig.exists("roms/psx/Alpha (USA).m3u"));
    assert!(rig.exists("roms/psx/Beta (USA) (Disc 1).chd"));
    assert!(!rig.exists("roms/psx/Beta (USA).m3u"));
    assert_eq!(rig.read("ES-DE/gamelists/psx/gamelist.xml"), list);
}

#[test]
fn an_interruption_between_sets_keeps_the_set_done_starts_no_other_and_fails_the_run() {
    let rig = failing_second_set();
    let calls = Cell::new(0);
    // Asked once for the system, once before Alpha, once before each of Alpha's five steps, and
    // then before Beta: it fires there.
    let interrupted = || {
        calls.set(calls.get() + 1);
        calls.get() >= 8
    };

    let report = rig.run_with("", false, false, &Running(Some(Vec::new())), &interrupted);

    assert!(
        rig.exists("roms/psx/Alpha (USA).m3u/Alpha (USA).m3u"),
        "Alpha is done"
    );
    assert!(
        rig.exists("roms/psx/Beta (USA) (Disc 1).chd"),
        "Beta was never started"
    );
    assert!(!rig.exists("roms/psx/Beta (USA).m3u"));
    assert_eq!(report.of(Kind::PutBack).count(), 0);
    assert!(report.interrupted);
    assert!(!report.succeeded());
    assert!(emukeep_core::import::text(&report).contains("interrupted"));
}
