//! What PCSX2, DuckStation and Azahar write for a display profile: each one's own resolution key
//! from the base height of the system it emulates, and its aspect key where it has one.

mod support;

use emukeep_core::adapters::display::ProfileEntries;
use emukeep_core::adapters::{Adapter, AzaharAdapter, DuckstationAdapter, Pcsx2Adapter};
use emukeep_core::intent::{Aspect, RenderTarget};
use support::display::{Wanted, install_of, int, native_host, text, written};
use support::homes::Home;

fn pcsx2(wanted: &Wanted) -> ProfileEntries {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = Pcsx2Adapter::new("pcsx2", native_host(home.path()));
    adapter
        .display_entries(&install_of(&adapter), &wanted.matched())
        .expect("PCSX2 stages the profile")
}

fn duckstation(wanted: &Wanted) -> ProfileEntries {
    let home = Home::from_fixture("duckstation-native");
    let adapter = DuckstationAdapter::new("duckstation", native_host(home.path()));
    adapter
        .display_entries(&install_of(&adapter), &wanted.matched())
        .expect("DuckStation stages the profile")
}

fn azahar(wanted: &Wanted) -> ProfileEntries {
    let home = Home::from_fixture("azahar-native");
    let adapter = AzaharAdapter::new("azahar", native_host(home.path()));
    adapter
        .display_entries(&install_of(&adapter), &wanted.matched())
        .expect("Azahar stages the profile")
}

#[test]
fn pcsx2_writes_the_multiplier_in_the_ps2s_360_line_steps_and_its_aspect_names() {
    // Its own drop-down calls 4x about 1440p and 3x about 1080p.
    let found = pcsx2(&Wanted::nothing().height(1440).aspect(Aspect::Native));
    assert_eq!(
        written(&found),
        [
            int("PCSX2.ini", "EmuCore/GS", "upscale_multiplier", 4),
            text("PCSX2.ini", "EmuCore/GS", "AspectRatio", "Auto 4:3/3:2"),
        ]
    );

    let found = pcsx2(&Wanted::nothing().height(1081).aspect(Aspect::Display));
    assert_eq!(
        written(&found),
        [
            int("PCSX2.ini", "EmuCore/GS", "upscale_multiplier", 4),
            text("PCSX2.ini", "EmuCore/GS", "AspectRatio", "Stretch"),
        ]
    );
}

#[test]
fn duckstation_writes_six_times_for_1440p_the_ps1s_240_lines() {
    let found = duckstation(&Wanted::nothing().height(1440).aspect(Aspect::Display));

    assert_eq!(
        written(&found),
        [
            int("settings.ini", "GPU", "ResolutionScale", 6),
            text("settings.ini", "Display", "AspectRatio", "Stretch To Fill"),
        ]
    );
    let found = duckstation(&Wanted::nothing().height(1440).aspect(Aspect::Native));
    assert_eq!(
        written(&found)[1],
        text(
            "settings.ini",
            "Display",
            "AspectRatio",
            "Auto (Game Native)"
        )
    );
}

#[test]
fn a_duckstation_target_past_sixteen_times_is_capped_with_a_warning() {
    let found = duckstation(&Wanted::nothing().height(240 * 20));

    assert_eq!(
        written(&found),
        [int("settings.ini", "GPU", "ResolutionScale", 16)]
    );
    assert!(found.warnings[0].contains("20x") && found.warnings[0].contains("16x"));
}

#[test]
fn azahar_writes_the_resolution_factor_and_has_no_aspect_key_to_write() {
    let found = azahar(&Wanted::nothing().height(1440).aspect(Aspect::Native));
    assert_eq!(
        written(&found),
        [int("qt-config.ini", "Renderer", "resolution_factor", 6)]
    );
    assert!(found.warnings.is_empty(), "{:?}", found.warnings);

    let found = azahar(&Wanted::nothing().aspect(Aspect::Display));
    assert!(found.entries.is_empty());
    assert!(
        found.warnings[0].contains("azahar") && found.warnings[0].contains("no aspect key"),
        "{:?}",
        found.warnings
    );
}

#[test]
fn a_display_target_follows_the_output_and_is_not_written_without_one() {
    let found = pcsx2(
        &Wanted::nothing()
            .target(RenderTarget::Display)
            .output(Some((1280, 800))),
    );
    assert_eq!(
        written(&found),
        [int("PCSX2.ini", "EmuCore/GS", "upscale_multiplier", 3)]
    );

    let found = azahar(&Wanted::nothing().target(RenderTarget::Display).output(None));
    assert!(found.entries.is_empty());
    assert!(found.warnings[0].contains("no output was detected"));
}
