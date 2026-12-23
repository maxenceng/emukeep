//! What Dolphin writes for a display profile: the internal resolution from the base height of
//! the GameCube and the Wii, and the aspect ratio, from fixture homes.

mod support;

use emukeep_core::adapters::{Adapter, DolphinAdapter, Host};
use emukeep_core::intent::{Aspect, RenderTarget};
use support::display::{Wanted, int, text, written};
use support::homes::Home;

fn shown(wanted: &Wanted) -> emukeep_core::adapters::display::ProfileEntries {
    let home = Home::from_fixture("dolphin-flatpak");
    let adapter = DolphinAdapter::new("dolphin", Host::at(home.path()));
    let install = adapter.installs().remove(0);
    adapter
        .display_entries(&install, &wanted.matched())
        .expect("Dolphin stages the profile")
}

#[test]
fn a_1440p_target_is_three_times_the_gamecubes_480_lines_and_the_native_aspect_is_auto() {
    let found = shown(&Wanted::nothing().height(1440).aspect(Aspect::Native));

    assert_eq!(
        written(&found),
        [
            int("GFX.ini", "Settings", "InternalResolution", 3),
            text("GFX.ini", "Settings", "AspectRatio", "auto"),
        ]
    );
    assert!(found.warnings.is_empty(), "{:?}", found.warnings);
}

#[test]
fn the_display_aspect_stretches_and_a_target_of_display_uses_the_output_height() {
    let found = shown(
        &Wanted::nothing()
            .target(RenderTarget::Display)
            .aspect(Aspect::Display)
            .output(Some((3440, 1440))),
    );

    assert_eq!(
        written(&found),
        [
            int("GFX.ini", "Settings", "InternalResolution", 3),
            text("GFX.ini", "Settings", "AspectRatio", "stretch"),
        ]
    );
}

#[test]
fn a_target_of_display_with_no_output_is_not_written_and_a_warning_says_why() {
    let found = shown(&Wanted::nothing().target(RenderTarget::Display).output(None));

    assert!(found.entries.is_empty());
    assert_eq!(found.warnings.len(), 1);
    assert!(
        found.warnings[0].contains("no output was detected")
            && found.warnings[0].contains("no display in the fixture"),
        "{:?}",
        found.warnings
    );
}

#[test]
fn a_profile_that_asks_for_nothing_writes_nothing() {
    let found = shown(&Wanted::nothing());

    assert!(found.entries.is_empty() && found.warnings.is_empty());
}

#[test]
fn a_target_past_the_twelve_times_dolphin_offers_is_capped_and_says_so() {
    // 8640 / 480 = 18x; Dolphin's MaxInternalResolution is 12.
    let found = shown(&Wanted::nothing().height(8640));

    assert_eq!(
        written(&found),
        [int("GFX.ini", "Settings", "InternalResolution", 12)]
    );
    assert!(found.warnings[0].contains("18x") && found.warnings[0].contains("12x"));
}
