//! `doctor` on EmuDeck's AutoMap, which the command that runs it reads and hands in: what each
//! state is reported as, that the check never stops `apply`, and that a machine without EmuDeck
//! is told it does not apply.

mod support;

use emukeep_core::apply::Admission;
use emukeep_core::doctor::{
    AutoMapFinding, AutoMapState, Check, Feature, Gate, Report, Status, Targets, Usage,
};
use support::doctor::Fixture;

fn state(emulator: &str, launcher: Option<&str>, app: &str, on: bool, after: bool) -> AutoMapState {
    AutoMapState {
        emulator: emulator.to_owned(),
        launcher_value: launcher.map(str::to_owned),
        app_value: app.to_owned(),
        on,
        on_after_emudeck_applies: after,
    }
}

/// The three emulators, all off in both files.
fn all_off() -> Vec<AutoMapState> {
    ["dolphin", "cemu", "ryubing"]
        .map(|emulator| state(emulator, Some("false"), "false", false, false))
        .to_vec()
}

fn pads(report: &Report) -> &[Check] {
    match report.usage(Feature::Pads) {
        Usage::Used(checks) => checks,
        other => panic!("pads is {other:?}"),
    }
}

fn named<'a>(report: &'a Report, name: &str) -> &'a Check {
    pads(report)
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", pads(report)))
}

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");
    fixture
}

#[test]
fn without_emudeck_the_check_says_it_does_not_apply() {
    let report = fixture().examine_automap(AutoMapFinding::NotInstalled);

    let check = named(&report, "EmuDeck AutoMap");
    assert_eq!(check.status, Status::Ready);
    assert_eq!(check.detail, "does not apply: EmuDeck is not installed");
    assert!(report.is_ready());
}

#[test]
fn each_of_the_three_emulators_is_reported_with_its_state() {
    let mut states = all_off();
    states[0] = state("dolphin", Some("true"), "true", true, true);
    states[1] = state("cemu", None, "false", true, false);
    let report = fixture().examine_automap(AutoMapFinding::Read(states));

    let dolphin = named(&report, "AutoMap of dolphin");
    assert_eq!(dolphin.status, Status::Warning);
    assert_eq!(
        dolphin.detail,
        "on: EmuDeck's launcher rewrites dolphin's pad bindings at each launch (settings.sh: true)"
    );
    assert!(dolphin.fix.is_some());
    let cemu = named(&report, "AutoMap of cemu");
    assert_eq!(cemu.status, Status::Warning);
    assert!(
        cemu.detail.ends_with("(settings.sh: unset)"),
        "{}",
        cemu.detail
    );
    let ryubing = named(&report, "AutoMap of ryubing");
    assert_eq!(ryubing.status, Status::Ready);
    assert_eq!(
        ryubing.detail,
        "off: EmuDeck's launcher leaves ryubing's pad bindings alone (settings.sh: false)"
    );
}

#[test]
fn an_empty_value_is_shown_as_empty_and_not_as_nothing() {
    let report = fixture().examine_automap(AutoMapFinding::Read(vec![state(
        "dolphin",
        Some(""),
        "false",
        true,
        false,
    )]));

    assert!(
        named(&report, "AutoMap of dolphin")
            .detail
            .ends_with("(settings.sh: empty)")
    );
}

#[test]
fn agreeing_files_are_ready_and_disagreeing_ones_warn_naming_what_the_next_reapply_changes() {
    let agree = fixture().examine_automap(AutoMapFinding::Read(all_off()));
    let check = named(&agree, "EmuDeck settings agree");
    assert_eq!(check.status, Status::Ready);
    assert_eq!(
        check.detail,
        "settings.json and settings.sh agree on AutoMap"
    );

    let mut states = all_off();
    states[2] = state("ryubing", Some("false"), "true", false, true);
    states[0] = state("dolphin", Some("true"), "null", true, true);
    let disagree = fixture().examine_automap(AutoMapFinding::Read(states));
    let check = named(&disagree, "EmuDeck settings agree");
    assert_eq!(check.status, Status::Warning);
    assert_eq!(
        check.detail,
        "settings.json and settings.sh disagree about ryubing: settings.sh gives off now and settings.json would give on when EmuDeck applies its settings again"
    );
    assert!(check.fix.is_some());
}

#[test]
fn a_file_that_cannot_be_read_is_a_warning_and_not_a_state() {
    let report = fixture().examine_automap(AutoMapFinding::Unreadable(
        "/path/to/settings.sh: Permission denied".to_owned(),
    ));

    let check = named(&report, "EmuDeck AutoMap");
    assert_eq!(check.status, Status::Warning);
    assert_eq!(
        check.detail,
        "cannot be read, so whether AutoMap is on is not known: /path/to/settings.sh: Permission denied"
    );
}

#[test]
fn the_check_is_report_only_and_never_stops_apply() {
    let mut states = all_off();
    states[0] = state("dolphin", Some("true"), "false", true, false);
    for finding in [
        AutoMapFinding::Read(states),
        AutoMapFinding::Unreadable("x".to_owned()),
        AutoMapFinding::NotInstalled,
    ] {
        let report = fixture().examine_automap(finding);

        assert!(report.is_ready());
        assert!(matches!(
            report.gate(Feature::Pads, Targets::All),
            Gate::Go { .. }
        ));
        assert!(matches!(
            report.gate(Feature::Apply, Targets::All),
            Gate::Go { .. }
        ));
        assert_eq!(report.usage(Feature::Apply), &Usage::NotUsed);
    }
    // And a target's admission, which only the checks of apply decide, has no word of it.
    let report = fixture().examine_automap(AutoMapFinding::Read(all_off()));
    assert_eq!(
        report.admission("dolphin"),
        Admission::Go { warnings: vec![] }
    );
}

#[test]
fn a_report_that_cannot_load_the_intent_checks_nothing_of_it() {
    let report = Fixture::new().examine_automap(AutoMapFinding::Read(all_off()));

    assert_eq!(report.usage(Feature::Pads), &Usage::NotKnown);
}
