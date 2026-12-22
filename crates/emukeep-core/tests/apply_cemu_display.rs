//! `apply` choosing the resolution and aspect presets of the graphic packs the intent enables, for
//! the matched display profile: the preset whose `rules.txt` name matches the target size and
//! aspect, and a warning naming a pack with none.

mod support;

use emukeep_core::apply::Status;
use emukeep_core::intent::{Aspect, RenderTarget};
use support::apply::{Flags, machine, registry, run_displayed};
use support::display::Wanted;
use support::doctor::Fixture;

const CONFIG: &str = ".config/Cemu/settings.xml";

fn cemu(enable: &str) -> Fixture {
    let fixture = machine("cemu-native", "cemu", &format!("enable = [{enable}]\n"));
    fixture.intent_file("emukeep.toml", "[profile.tv]\n[profile.default]\n");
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
fn the_preset_named_after_the_target_size_and_the_native_ratio_is_chosen() {
    let fixture = cemu("\"Alpha\"");
    let before = fixture.home.read(CONFIG);

    // 16:9 at 1080p is 1920x1080: its preset has a condition, which is said, and the 16:9 one.
    let report = applied(
        &fixture,
        &Wanted::nothing().height(1080).aspect(Aspect::Native),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        before.replace(
            "<preset>1280x720</preset>",
            "<preset>1920x1080 (Full HD)</preset>"
        )
    );
}

#[test]
fn a_pack_with_no_preset_for_the_size_is_named_in_a_warning_and_left_as_it_is() {
    let fixture = cemu("\"Alpha\"");
    let before = fixture.home.read(CONFIG);

    // 3440x1440 at the display's 43:18, which Alpha does not offer.
    let report = applied(
        &fixture,
        &Wanted::nothing()
            .height(1440)
            .aspect(Aspect::Display)
            .output(Some((3440, 1440))),
    );

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(fixture.home.read(CONFIG), before);
    let warnings = &report.targets[0].warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("`Alpha`") && w.contains("3440x1440")),
        "{warnings:?}"
    );
}

#[test]
fn a_pack_with_no_resolution_presets_is_not_touched_and_says_nothing() {
    let fixture = cemu("\"Gamma\", \"Beta\", \"Own\"");

    let report = applied(&fixture, &Wanted::nothing().height(1080));

    assert!(
        report.targets[0].warnings.is_empty(),
        "{:?}",
        report.targets[0].warnings
    );
}

#[test]
fn a_target_of_display_follows_the_output_and_without_one_chooses_nothing() {
    let fixture = cemu("\"Alpha\"");
    let report = applied(
        &fixture,
        &Wanted::nothing()
            .target(RenderTarget::Display)
            .output(Some((1280, 720))),
    );
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    // The fixture holds the bare size, and the pack's preset for it is `1280x720 (HD)`.
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("<preset>1280x720 (HD)</preset>")
    );

    let fixture = cemu("\"Alpha\"");
    let report = applied(
        &fixture,
        &Wanted::nothing().target(RenderTarget::Display).output(None),
    );
    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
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
fn a_preset_the_intent_names_in_another_category_is_kept_beside_the_chosen_ones() {
    let fixture = cemu("{ name = \"Beta\", presets = { \"\" = \"Fancy\" } }, \"Alpha\"");

    let report = applied(&fixture, &Wanted::nothing().height(1080));

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    assert!(text.contains("<preset>Fancy</preset>"), "{text}");
    assert!(
        text.contains("<preset>1920x1080 (Full HD)</preset>"),
        "{text}"
    );
}
