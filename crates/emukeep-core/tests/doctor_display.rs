//! `doctor`'s display check: what was detected, the profile that matched and why, listed under
//! `apply / prune` and `launch`. The command that runs `doctor` detects and matches, and a fake
//! stands in for it here, so no test reads a display.

mod support;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use support::apply::machine;
use support::display::Wanted;
use support::doctor::Fixture;

const PROFILES: &str = "[profile.tv]\ntarget = \"2160p\"\n[profile.default]\n";

fn fixture(profiles: &str) -> Fixture {
    let fixture = machine("dolphin-native", "dolphin", "");
    fixture.intent_file("emukeep.toml", profiles);
    fixture
}

fn display(report: &Report, feature: Feature) -> Option<Check> {
    match report.usage(feature) {
        Usage::Used(checks) => checks.iter().find(|c| c.name == "display").cloned(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_was_detected_and_the_profile_that_matched_are_reported_under_apply_and_launch() {
    let report =
        fixture(PROFILES).examine_display(&|_| Ok(Some(Wanted::nothing().profile("tv").matched())));

    for feature in [Feature::Apply, Feature::Launch] {
        let check = display(&report, feature).expect("the display check");
        assert_eq!(check.status, Status::Ready, "every input is known");
        assert!(check.detail.contains("profile `tv`"), "{check:?}");
        assert!(
            check
                .messages
                .iter()
                .any(|m| m.starts_with("output size: 2560x1440")),
            "{check:?}"
        );
    }
}

#[test]
fn an_unknown_input_is_a_warning_with_its_reason_and_never_stops_apply() {
    let report = fixture(PROFILES).examine_display(&|_| {
        Ok(Some(
            Wanted::nothing().profile("default").output(None).matched(),
        ))
    });

    let check = display(&report, Feature::Apply).expect("the display check");
    assert_eq!(check.status, Status::Warning);
    assert!(
        check
            .messages
            .iter()
            .any(|m| m == "output size: unknown (no display in the fixture)"),
        "{check:?}"
    );
    assert!(
        matches!(report.gate(Feature::Apply, Targets::Each), Gate::Go { .. }),
        "{report:?}"
    );
}

#[test]
fn a_forced_profile_the_intent_lacks_is_missing_and_stops_apply_listing_the_names() {
    let report = fixture(PROFILES).examine_display(&|intent| {
        emukeep_core::display::match_profile(
            intent.profiles(),
            &Wanted::nothing().matched().detection,
            Some(emukeep_core::display::Forced {
                name: "tvv",
                by: "--profile",
            }),
        )
    });

    let check = display(&report, Feature::Apply).expect("the display check");
    assert_eq!(check.status, Status::Missing);
    assert!(
        check.detail.contains("no display profile `tvv`"),
        "{check:?}"
    );
    assert!(check.detail.contains("tv, default"), "{check:?}");
    assert!(matches!(
        report.gate(Feature::Apply, Targets::Each),
        Gate::Stop { .. }
    ));
}

#[test]
fn an_intent_with_no_profile_has_no_display_check_unless_one_is_forced() {
    let detection = Wanted::nothing().matched().detection;
    let matched = |forced: Option<&'static str>| {
        let detection = detection.clone();
        move |intent: &emukeep_core::intent::Intent| {
            emukeep_core::display::match_profile(
                intent.profiles(),
                &detection,
                forced.map(|name| emukeep_core::display::Forced {
                    name,
                    by: "--profile",
                }),
            )
        }
    };

    let report = fixture("").examine_display(&matched(None));
    assert_eq!(display(&report, Feature::Apply), None);

    let forced = fixture("").examine_display(&matched(Some("default")));
    let check = display(&forced, Feature::Apply).expect("a forced profile is checked");
    assert!(check.detail.contains("profile `default`"), "{check:?}");
}

#[test]
fn the_json_report_carries_the_check() {
    let report =
        fixture(PROFILES).examine_display(&|_| Ok(Some(Wanted::nothing().profile("tv").matched())));

    let json = emukeep_core::doctor::json(&report);

    assert!(json.contains(r#""name":"display""#), "{json}");
    assert!(json.contains("profile `tv`"), "{json}");
}
