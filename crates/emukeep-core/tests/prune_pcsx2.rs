//! `prune` on PCSX2: a game's file stacks over the input profile it names and `PCSX2.ini`, and
//! PCSX2 reads section and key names without regard to case.

mod support;

use emukeep_core::apply::Status;
use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const GAME: &str = ".config/PCSX2/gamesettings/SLUS-21269_28703748.ini";
const PROFILE: &str = ".config/PCSX2/inputprofiles/Handheld.ini";

fn dry(fixture: &Fixture) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &["pcsx2"], false, &backups)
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
fn a_key_equal_to_pcsx2_inis_value_is_redundant_whatever_its_case() {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    // PCSX2.ini holds `upscale_multiplier = 4` under `[EmuCore/GS]` and `EnablePatches = true`.
    write(
        &fixture,
        GAME,
        "[emucore/gs]\nUpscale_Multiplier = 4\n[EmuCore]\nEnablePatches = true\nEnableCheats = true\n",
    );

    let report = dry(&fixture);

    assert_eq!(
        redundant(&report),
        ["emucore/gs.Upscale_Multiplier", "EmuCore.EnablePatches"]
    );
}

#[test]
fn a_key_that_differs_from_pcsx2_ini_or_that_it_lacks_is_kept() {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    write(
        &fixture,
        GAME,
        "[EmuCore/GS]\nupscale_multiplier = 2\nNoSuchKey = 1\n",
    );

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_key_equal_to_pcsx2_ini_is_kept_when_the_input_profile_it_names_holds_another_value() {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    write(
        &fixture,
        GAME,
        "[EmuCore]\nInputProfileName = Handheld\n[Pad]\nPointerXScale = 8\n",
    );
    // PCSX2.ini holds 8; the profile the game names holds 3, which is what is read without it.
    write(&fixture, PROFILE, "[Pad]\nPointerXScale = 3\n");

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_key_equal_to_the_input_profiles_value_is_redundant() {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    write(
        &fixture,
        GAME,
        "[EmuCore]\nInputProfileName = Handheld\n[Pad]\nPointerXScale = 3\n",
    );
    write(&fixture, PROFILE, "[Pad]\nPointerXScale = 3\n");

    assert_eq!(redundant(&dry(&fixture)), ["Pad.PointerXScale"]);
}

#[test]
fn an_input_profile_that_is_not_there_is_listed_and_removed_with_the_rest_kept_byte_for_byte() {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    write(
        &fixture,
        GAME,
        "# note\r\n[EmuCore]\r\nInputProfileName = Gone\r\n\r\n[EmuCore/GS]\r\nupscale_multiplier = 2\r\n",
    );
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    let report = run(&fixture, &registry(&fixture), &["pcsx2"], true, &backups);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(outcome.files[0].missing[0].profile, "Gone");
    assert_eq!(
        fixture.home.read(GAME),
        "# note\r\n[EmuCore]\r\n\r\n[EmuCore/GS]\r\nupscale_multiplier = 2\r\n"
    );
}

#[test]
fn a_key_the_intent_sets_for_the_game_is_pinned() {
    let fixture = machine(
        "pcsx2-native",
        "pcsx2",
        "[game.SLUS-21269_28703748.\"GameSettings.ini\".\"EmuCore/GS\"]\nupscale_multiplier = 4\n",
    );
    write(&fixture, GAME, "[EmuCore/GS]\nupscale_multiplier = 4\n");

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_hotkey_is_judged_against_pcsx2_ini_with_the_profile_left_out() {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    // PCSX2.ini holds `ShutdownVM = SDL-0/Back & SDL-0/Start`. The profile's hotkeys are not read
    // unless it sets `UseProfileHotkeyBindings`, so the game's key equal to the profile's is kept
    // and the one equal to PCSX2.ini's is redundant.
    write(
        &fixture,
        PROFILE,
        "[Hotkeys]\nShutdownVM = Keyboard/Escape\nToggleTurbo = Keyboard/T\n",
    );
    write(
        &fixture,
        GAME,
        "[EmuCore]\nInputProfileName = Handheld\n\
         [Hotkeys]\nShutdownVM = SDL-0/Back & SDL-0/Start\nToggleTurbo = Keyboard/T\n",
    );
    assert_eq!(redundant(&dry(&fixture)), ["Hotkeys.ShutdownVM"]);

    // With the profile's own hotkeys on, they are read from the profile alone.
    write(
        &fixture,
        PROFILE,
        "[Pad]\nUseProfileHotkeyBindings = true\n[Hotkeys]\nShutdownVM = Keyboard/Escape\n",
    );
    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}
