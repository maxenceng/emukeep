//! `prune` never lists or removes a key a semantic entry of the intent writes for a game: a
//! per-game layout's input profile, and a display profile's keys. Hotkeys are written to the main
//! config of every emulator that has them, never to a per-game file, so no per-game key is theirs.

mod support;

use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const GAME: &str = ".config/PCSX2/gamesettings/SLUS-21269_28703748.ini";
const LAYOUT: &str = "[layout.ps2]\n[layout.ps2.game.SLUS-21269_28703748]\ncross = \"east\"\n";
const PROFILE: &str = "[profile.tv]\ntarget = \"1440p\"\n[profile.default]\n";

fn pcsx2(intent: &str, game: &str) -> Fixture {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    fixture.intent_file("emukeep.toml", intent);
    write(&fixture, GAME, game);
    fixture
}

fn go(fixture: &Fixture, apply: bool) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &["pcsx2"], apply, &backups)
}

#[test]
fn the_profile_name_a_games_layout_writes_is_pinned_even_when_the_profile_is_not_there() {
    let text = "[EmuCore]\nInputProfileName = emukeep-ps2-SLUS-21269_28703748\n";
    let fixture = pcsx2(LAYOUT, text);

    let dry = go(&fixture, false);
    let file = &dry.targets[0].files[0];
    assert!(file.missing[0].pinned, "{file:?}");
    assert_eq!(file.removable(), 0);

    go(&fixture, true);
    assert_eq!(fixture.home.read(GAME), text);
}

#[test]
fn a_layout_for_another_game_does_not_pin_this_games_profile_name() {
    let text = "[EmuCore]\nInputProfileName = Gone\n";
    let fixture = pcsx2(
        "[layout.ps2]\n[layout.ps2.game.SLUS-99999_00000000]\ncross = \"east\"\n",
        text,
    );

    let report = go(&fixture, false);

    assert!(!report.targets[0].files[0].missing[0].pinned);
}

#[test]
fn a_layout_without_a_game_does_not_pin_a_games_profile_name() {
    let fixture = pcsx2("[layout.ps2]\n", "[EmuCore]\nInputProfileName = Gone\n");

    assert!(!go(&fixture, false).targets[0].files[0].missing[0].pinned);
}

#[test]
fn a_display_profiles_keys_are_pinned_in_every_games_file() {
    // PCSX2.ini holds upscale_multiplier = 4, so the game's 4 would be redundant if unpinned.
    let text = "[EmuCore/GS]\nupscale_multiplier = 4\n";
    let fixture = pcsx2(PROFILE, text);

    let dry = go(&fixture, false);
    assert!(
        dry.targets[0].files.iter().all(|f| f.redundant.is_empty()),
        "{dry:?}"
    );

    go(&fixture, true);
    assert_eq!(fixture.home.read(GAME), text);
}

#[test]
fn without_the_profile_the_same_key_is_redundant() {
    let fixture = pcsx2("", "[EmuCore/GS]\nupscale_multiplier = 4\n");

    assert_eq!(go(&fixture, false).targets[0].files[0].redundant.len(), 1);
}

#[test]
fn a_layouts_keys_are_pinned_in_a_retroarch_game_file_too() {
    // RetroArch writes a game's layout into its existing override file.
    let fixture = machine("retroarch-native", "retroarch", "");
    fixture.intent_file(
        "emukeep.toml",
        "[layout.retropad]\n[layout.retropad.game.Game]\na = \"east\"\n",
    );
    let main = fixture.home.read(".config/retroarch/retroarch.cfg");
    write(
        &fixture,
        ".config/retroarch/retroarch.cfg",
        &format!("{main}\ninput_player1_joypad_index = \"1\"\n"),
    );
    let text = "input_player1_joypad_index = \"1\"\n";
    write(&fixture, ".config/retroarch/config/Flycast/Game.cfg", text);
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    let report = run(
        &fixture,
        &registry(&fixture),
        &["retroarch"],
        true,
        &backups,
    );

    assert!(
        report.targets[0]
            .files
            .iter()
            .all(|f| f.redundant.is_empty()),
        "{report:?}"
    );
    assert_eq!(
        fixture
            .home
            .read(".config/retroarch/config/Flycast/Game.cfg"),
        text
    );
}
