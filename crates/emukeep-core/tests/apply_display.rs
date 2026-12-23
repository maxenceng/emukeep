//! `apply` writing the matched display profile: its native entries, its render target and aspect
//! through the adapter, and nothing of a profile that did not match, on Dolphin's fixture home.

mod support;

use emukeep_core::apply::{Change, Status};
use emukeep_core::intent::{Aspect, RenderTarget};
use support::apply::{Flags, machine, registry, run, run_displayed};
use support::display::Wanted;
use support::doctor::Fixture;

const CONFIG: &str = ".config/dolphin-emu/GFX.ini";
const GAME: &str = ".local/share/dolphin-emu/GameSettings/GALE01.ini";

const PROFILES: &str = "\
[profile.tv]
target = \"2160p\"
aspect = \"display\"

[profile.tv.dolphin.\"GFX.ini\".Settings]
MSAA = \"0x00000004\"

[profile.deck]
target = \"720p\"

[profile.deck.dolphin.\"GFX.ini\".Settings]
SSAA = true

[profile.default]
";

fn dolphin(emulator: &str) -> Fixture {
    let fixture = machine("dolphin-native", "dolphin", emulator);
    fixture.intent_file("emukeep.toml", PROFILES);
    fixture
}

fn applied(fixture: &Fixture, wanted: &Wanted) -> emukeep_core::apply::Report {
    run_displayed(
        fixture,
        &registry(fixture),
        &[],
        Flags::default(),
        Some(&wanted.matched()),
    )
}

#[test]
fn the_matched_profile_writes_its_native_entries_its_target_and_its_aspect() {
    let fixture = dolphin("");
    let before = fixture.home.read(CONFIG);

    let report = applied(
        &fixture,
        &Wanted::nothing()
            .profile("tv")
            .target(RenderTarget::Height(2160))
            .aspect(Aspect::Display),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    // 2160 / 480 is 4.5, so 5x; the display's aspect is `stretch`, the enum's 3.
    assert_eq!(
        fixture.home.read(CONFIG),
        before
            .replace("InternalResolution = 3", "InternalResolution = 5")
            .replace("AspectRatio = 0", "AspectRatio = 3")
            .replace("MSAA = 0x00000002", "MSAA = 0x00000004")
    );
    let keys = report.targets[0]
        .changes
        .iter()
        .find_map(|change| match change {
            Change::Keys { keys, .. } => Some(keys.clone()),
            _ => None,
        });
    assert_eq!(
        keys.expect("the keys changed").len(),
        3,
        "the resolution, the aspect and MSAA"
    );
}

#[test]
fn a_key_only_a_profile_that_did_not_match_sets_is_left_as_the_file_holds_it() {
    let fixture = dolphin("");

    applied(&fixture, &Wanted::nothing().profile("tv").height(2160));

    // The `deck` profile sets SSAA, which the file holds as False.
    assert!(fixture.home.read(CONFIG).contains("SSAA = False"));
}

#[test]
fn a_game_entry_still_wins_in_the_games_own_file() {
    let fixture =
        dolphin("[game.GALE01.\"GameSettings.ini\".Video_Settings]\nInternalResolution = 7\n");
    let wanted = Wanted::nothing().profile("tv").height(2160);

    let report = applied(&fixture, &wanted);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(fixture.home.read(CONFIG).contains("InternalResolution = 5"));
    assert!(fixture.home.read(GAME).contains("InternalResolution = 7"));
}

#[test]
fn without_a_display_a_profile_entry_is_not_written() {
    let fixture = dolphin("");
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(fixture.home.read(CONFIG), before);
    assert!(report.display.is_none());
}

#[test]
fn the_report_names_the_profile_it_wrote_and_why_it_matched() {
    let fixture = dolphin("");

    let report = applied(&fixture, &Wanted::nothing().profile("tv").height(2160));

    let display = report.display.expect("the display profile is reported");
    assert_eq!(
        (display.profile.as_str(), display.why.as_str()),
        ("tv", "a fixture")
    );
}

#[test]
fn a_target_of_display_with_no_output_writes_no_resolution_and_warns() {
    let fixture = dolphin("");
    let wanted = Wanted::nothing()
        .profile("tv")
        .target(RenderTarget::Display)
        .output(None);

    let report = applied(&fixture, &wanted);

    // Only the profile's MSAA entry is written.
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(fixture.home.read(CONFIG).contains("InternalResolution = 3"));
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("no output was detected")),
        "{:?}",
        report.targets[0].warnings
    );
}

#[test]
fn a_dry_run_lists_the_display_keys_and_writes_nothing() {
    let fixture = dolphin("");
    let before = fixture.home.read(CONFIG);

    let report = run_displayed(
        &fixture,
        &registry(&fixture),
        &[],
        Flags {
            dry_run: true,
            ..Flags::default()
        },
        Some(&Wanted::nothing().profile("tv").height(2160).matched()),
    );

    assert_eq!(report.targets[0].status, Status::Written);
    assert_eq!(fixture.home.read(CONFIG), before);
}

const RYUBING: &str = ".config/Ryujinx";
const GAME_ID: &str = "01007300020fa000";

#[test]
fn ryubing_game_files_get_the_profile_values_as_they_get_global_ones() {
    let fixture = machine(
        "ryubing-native",
        "ryubing",
        &format!("[game.\"{GAME_ID}\".\"Config.json\"]\naudio_volume = 0.5\n"),
    );
    fixture.intent_file(
        "emukeep.toml",
        "[profile.handheld]\ntarget = \"1440p\"\ndocked = false\n\n\
         [profile.handheld.ryubing.\"Config.json\"]\nscaling_filter = \"Fsr\"\n\n\
         [profile.default]\n",
    );

    let report = applied(
        &fixture,
        &Wanted::nothing()
            .profile("handheld")
            .height(1440)
            .docked(false),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    for file in ["Config.json", &format!("games/{GAME_ID}/Config.json")] {
        let text = fixture.home.read(&format!("{RYUBING}/{file}"));
        // 720 handheld lines reach 1440 at 2x.
        assert!(text.contains("\"res_scale\": 2,"), "{file}: {text}");
        assert!(text.contains("\"docked_mode\": false"), "{file}: {text}");
        assert!(
            text.contains("\"scaling_filter\": \"Fsr\""),
            "{file}: {text}"
        );
    }
}

#[test]
fn a_key_the_matched_profile_sets_is_not_lacking_in_a_new_games_file() {
    // A game with no file yet gets a copy of the global file as the run leaves it, which the
    // profile's entry puts the key in.
    const NEW_GAME: &str = "01007300020fb000";
    let fixture = machine(
        "ryubing-native",
        "ryubing",
        &format!("[game.\"{NEW_GAME}\".\"Config.json\"]\nsome_newer_key = false\n"),
    );
    fixture.intent_file(
        "emukeep.toml",
        "[profile.tv]\n[profile.tv.ryubing.\"Config.json\"]\nsome_newer_key = true\n\n\
         [profile.default]\n",
    );

    let report = applied(&fixture, &Wanted::nothing().profile("tv"));

    let lacking: Vec<_> = report.targets[0]
        .warnings
        .iter()
        .filter(|w| w.contains("holds no value for") && w.contains(NEW_GAME))
        .collect();
    assert!(lacking.is_empty(), "{lacking:?}");
}
