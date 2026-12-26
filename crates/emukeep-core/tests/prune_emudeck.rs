//! `prune` on EmuDeck's own Dolphin GameSettings and Profiles, copied unedited from its
//! repository: 15 games name a Wiimote profile EmuDeck does not ship.

mod support;

use std::fs;

use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run};

const GAMES: &str = ".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/GameSettings";

fn dry(fixture: &Fixture) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &["dolphin"], false, &backups)
}

/// Each reference listed, as `game: key = profile`, sorted.
fn listed(report: &Report) -> Vec<String> {
    let mut found: Vec<String> = report.targets[0]
        .files
        .iter()
        .flat_map(|file| {
            file.missing
                .iter()
                .filter(|m| !m.pinned)
                .map(|m| format!("{}: {} = {}", file.game, m.key.key, m.profile))
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_fifteen_wiimote_profiles_emudeck_does_not_ship_are_listed() {
    let fixture = machine("dolphin-emudeck", "dolphin", "");

    let report = dry(&fixture);

    let found = listed(&report);
    assert_eq!(found.len(), 15, "{found:#?}");
    for expected in [
        "RMGE01: WiimoteProfile1 = galaxy",
        "R8PE01: WiimoteProfile1 = paper",
        "SVTEXS: WiimoteProfile1 = classic",
        "RSRE8P: WiimoteProfile1 = sonsecret",
    ] {
        assert!(
            found.iter().any(|f| f == expected),
            "{expected} in {found:#?}"
        );
    }
    assert!(
        found.iter().all(|f| f.contains("WiimoteProfile1")),
        "{found:#?}"
    );
    // The shipped files hold no other redundant key, and each code of them stays.
    let redundant: usize = report.targets[0]
        .files
        .iter()
        .map(|f| f.redundant.len())
        .sum();
    assert_eq!(redundant, 0);
    assert!(
        report.targets[0]
            .files
            .iter()
            .all(|f| !f.deleted || f.missing.len() == 1)
    );
}

#[test]
fn a_key_the_intent_pins_is_reported_as_pinned_and_the_rest_are_still_listed() {
    let fixture = machine(
        "dolphin-emudeck",
        "dolphin",
        "[game.RK5E01.\"GameSettings.ini\".Controls]\nWiimoteProfile1 = \"yarn\"\n\
         [game.GALE01.\"GameSettings.ini\".Core]\nCPUThread = true\n",
    );

    let report = dry(&fixture);

    let found = listed(&report);
    assert_eq!(found.len(), 14, "{found:#?}");
    assert!(found.iter().all(|f| !f.starts_with("RK5E01")), "{found:#?}");
    let pinned: Vec<_> = report.targets[0]
        .files
        .iter()
        .flat_map(|file| {
            file.missing
                .iter()
                .filter(|m| m.pinned)
                .map(|m| (&*file.game, &*m.profile))
        })
        .collect();
    assert_eq!(pinned, [("RK5E01", "yarn")]);
}

#[test]
fn apply_removes_the_references_and_deletes_a_file_left_with_nothing() {
    let fixture = machine("dolphin-emudeck", "dolphin", "");
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    let report = run(&fixture, &registry(&fixture), &["dolphin"], true, &backups);

    assert!(report.succeeded(), "{report:?}");
    let dir = fixture.home.path().join(GAMES);
    // EmuDeck's Galaxy file holds only the reference.
    assert!(!dir.join("RMGE01.ini").exists());
    // Smash's file holds codes, which stay as they were.
    let melee = fs::read_to_string(dir.join("GALE01.ini")).expect("the file");
    assert!(melee.contains("$Unlock All Characters and Stages"));
}
