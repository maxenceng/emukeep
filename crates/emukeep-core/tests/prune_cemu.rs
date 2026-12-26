//! `prune` on Cemu: Cemu reads a game's own profile instead of the one it ships, never both, so a
//! key a game's profile lacks reads as Cemu's built-in value, and deleting the file brings the
//! shipped profile back.

mod support;

use emukeep_core::apply::Status;
use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const OWN: &str = ".config/Cemu/gameProfiles/00050000101c9500.ini";
const SHIPPED_ID: &str = "0005000010101a00";
const SHIPPED_OWN: &str = ".config/Cemu/gameProfiles/0005000010101a00.ini";

fn dry(fixture: &Fixture) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &["cemu"], false, &backups)
}

fn redundant(report: &Report) -> Vec<String> {
    report.targets[0]
        .files
        .iter()
        .flat_map(|file| &file.redundant)
        .map(|r| format!("{}.{}", r.key.section.as_deref().unwrap_or(""), r.key.key))
        .collect()
}

#[test]
fn a_key_that_equals_the_built_in_value_is_redundant_whatever_its_case_and_form() {
    let fixture = machine("cemu-native", "cemu", "");
    write(
        &fixture,
        OWN,
        "[general]\nLoadSharedLibraries = 1\nstartWithPadView = true\n[Graphics]\n\
         accurateShaderMul = TRUE\n[CPU]\nthreadQuantum = 45000\ncpuMode = Auto\n",
    );

    let report = dry(&fixture);

    assert_eq!(
        redundant(&report),
        [
            "general.LoadSharedLibraries",
            "Graphics.accurateShaderMul",
            "CPU.threadQuantum",
            "CPU.cpuMode"
        ]
    );
}

#[test]
fn the_profile_cemu_ships_is_no_layer_under_a_game_profile() {
    // Cemu ships `startWithPadView = true` for this title, and reads it only when the game has no
    // file: with one, a key it lacks is the built-in `false`, so the key is redundant.
    let fixture = machine("cemu-native", "cemu", "");
    write(
        &fixture,
        SHIPPED_OWN,
        "[General]\nstartWithPadView = false\n",
    );

    let report = dry(&fixture);
    let shipped = report.targets[0]
        .files
        .iter()
        .find(|file| file.game == SHIPPED_ID)
        .expect("the game's file");
    assert_eq!(shipped.redundant.len(), 1);
    assert_eq!(shipped.redundant[0].key.key, "startWithPadView");
}

#[test]
fn a_file_with_nothing_left_stays_when_cemu_ships_a_profile_for_the_title() {
    let fixture = machine("cemu-native", "cemu", "");
    write(
        &fixture,
        SHIPPED_OWN,
        "[General]\nstartWithPadView = false\n",
    );
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    let report = run(&fixture, &registry(&fixture), &["cemu"], true, &backups);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(fixture.home.read(SHIPPED_OWN), "[General]\n");
    assert!(report.targets[0].files[0].kept.is_some());
    assert!(!report.targets[0].files[0].deleted);
}

#[test]
fn a_file_with_nothing_left_is_deleted_when_cemu_ships_no_profile_for_the_title() {
    let fixture = machine("cemu-native", "cemu", "");
    write(&fixture, OWN, "[General]\nloadSharedLibraries = true\n");
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    run(&fixture, &registry(&fixture), &["cemu"], true, &backups);

    assert!(!fixture.home.path().join(OWN).exists());
}

#[test]
fn the_graphics_api_is_compared_with_settings_xml() {
    let fixture = machine("cemu-native", "cemu", "");
    write(&fixture, OWN, "[Graphics]\ngraphics_api = 1\n");
    // The fixture's settings.xml holds no <api>: Cemu's own default decides.
    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());

    write(
        &fixture,
        ".config/Cemu/settings.xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n    <Graphic>\n        <api>1</api>\n    </Graphic>\n</content>\n",
    );
    assert_eq!(redundant(&dry(&fixture)), ["Graphics.graphics_api"]);

    write(&fixture, OWN, "[Graphics]\ngraphics_api = 0\n");
    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_controller_profile_that_is_not_there_is_listed_and_one_that_is_is_not() {
    let fixture = machine("cemu-native", "cemu", "");
    // The fixture has controllerProfiles/controller0.xml.
    write(
        &fixture,
        OWN,
        "[Controller]\ncontroller1 = controller0\ncontroller2 = stand-in\ncontroller3 =\n",
    );
    write(&fixture, ".config/Cemu/controllerProfiles/old.txt", "x");
    write(
        &fixture,
        OWN,
        "[Controller]\ncontroller1 = controller0\ncontroller2 = stand-in\ncontroller3 =\ncontroller4 = old\n",
    );

    let report = dry(&fixture);

    let missing: Vec<_> = report.targets[0].files[0]
        .missing
        .iter()
        .map(|m| (&*m.key.key, &*m.profile))
        .collect();
    assert_eq!(missing, [("controller2", "stand-in")]);
}

#[test]
fn a_key_the_intent_sets_is_pinned() {
    let fixture = machine(
        "cemu-native",
        "cemu",
        "[game.00050000101c9500.\"gameProfile.ini\".General]\nloadSharedLibraries = true\n",
    );
    write(&fixture, OWN, "[General]\nloadSharedLibraries = true\n");

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn removing_a_key_keeps_every_other_byte_of_the_profile() {
    let fixture = machine("cemu-native", "cemu", "");
    write(
        &fixture,
        OWN,
        "# mine\r\n[General]\r\nloadSharedLibraries = true\r\n\r\n[Graphics]\r\n  accurateShaderMul = false # why\r\n",
    );
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    run(&fixture, &registry(&fixture), &["cemu"], true, &backups);

    assert_eq!(
        fixture.home.read(OWN),
        "# mine\r\n[General]\r\n\r\n[Graphics]\r\n  accurateShaderMul = false # why\r\n"
    );
}
