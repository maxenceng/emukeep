mod support;

use emukeep_core::apply::Status;
use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const GAME: &str = ".local/share/duckstation/gamesettings/SLUS-00594.ini";
const PROFILE: &str = ".local/share/duckstation/inputprofiles/Handheld.ini";

fn dry(fixture: &Fixture) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(
        fixture,
        &registry(fixture),
        &["duckstation"],
        false,
        &backups,
    )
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
fn a_key_equal_to_settings_inis_value_is_redundant_and_a_different_one_is_kept() {
    let fixture = machine("duckstation-native", "duckstation", "");
    write(
        &fixture,
        GAME,
        "[GPU]\nResolutionScale = 3\nMultisamples = 2\nNoSuchKey = 1\n",
    );

    assert_eq!(redundant(&dry(&fixture)), ["GPU.ResolutionScale"]);
}

#[test]
fn section_and_key_names_are_compared_with_their_case() {
    let fixture = machine("duckstation-native", "duckstation", "");
    write(&fixture, GAME, "[gpu]\nresolutionscale = 3\n");

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_profile_that_is_not_there_is_listed_and_one_that_is_is_not() {
    let fixture = machine("duckstation-native", "duckstation", "");
    write(
        &fixture,
        GAME,
        "[ControllerPorts]\nInputProfileName = Gone\n",
    );
    let report = dry(&fixture);
    let missing = &report.targets[0].files[0].missing;
    assert_eq!(missing[0].profile, "Gone");

    write(
        &fixture,
        GAME,
        "[ControllerPorts]\nInputProfileName = Handheld\n",
    );
    let report = dry(&fixture);
    assert_eq!(report.targets[0].status, Status::Unchanged);
    assert!(report.targets[0].files.is_empty());
}

#[test]
fn the_profile_is_a_layer_unless_the_game_keeps_its_own_controls() {
    let fixture = machine("duckstation-native", "duckstation", "");
    write(&fixture, PROFILE, "[GPU]\nResolutionScale = 5\n");
    write(
        &fixture,
        GAME,
        "[ControllerPorts]\nInputProfileName = Handheld\n[GPU]\nResolutionScale = 3\n",
    );
    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());

    write(
        &fixture,
        GAME,
        "[ControllerPorts]\nInputProfileName = Handheld\nUseGameSettingsForController = true\n\
         [GPU]\nResolutionScale = 3\n",
    );
    assert_eq!(redundant(&dry(&fixture)), ["GPU.ResolutionScale"]);
}

#[test]
fn a_controller_key_is_kept_even_when_it_equals_settings_inis() {
    let fixture = machine("duckstation-native", "duckstation", "");
    write(
        &fixture,
        GAME,
        "[ControllerPorts]\nUseGameSettingsForController = true\n\
         [Pad1]\nType = AnalogController\nUp = SDL-0/DPadUp\n\
         [Hotkeys]\nFastForward = Keyboard/Tab\n[GPU]\nResolutionScale = 3\n",
    );

    assert_eq!(redundant(&dry(&fixture)), ["GPU.ResolutionScale"]);
}
