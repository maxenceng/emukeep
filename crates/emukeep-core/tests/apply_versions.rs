//! What the version tables decide before a target is written: a name becomes the install's
//! native value, and a value the install's release does not read refuses the target.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run, run_admitted};

const GFX: &str = ".config/dolphin-emu/GFX.ini";
const DOLPHIN: &str = ".config/dolphin-emu/Dolphin.ini";

#[test]
fn an_enum_name_is_written_as_the_native_value_of_the_installs_version() {
    let fixture = machine(
        "dolphin-native",
        "dolphin",
        "[\"GFX.ini\".Settings]\nAspectRatio = \"stretch\"\n",
    );
    let before = fixture.home.read(GFX);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(GFX),
        before.replace("AspectRatio = 0", "AspectRatio = 3")
    );
}

const DROPPED: &str = "[\"Dolphin.ini\".Core]\nAudioStretch = false\nSkipIPL = true\n";

#[test]
fn a_key_dropped_at_or_before_the_installs_version_refuses_the_target_and_writes_nothing() {
    let fixture = machine("dolphin-native", "dolphin", DROPPED);
    let before = (fixture.home.read(DOLPHIN), fixture.home.read(GFX));

    // Through the gate, which says it as `doctor` does, and with the gate open, where the
    // tables refuse it all the same.
    let gated = run(&fixture, &registry(&fixture), &[], Flags::default());
    let admitted = run_admitted(&fixture, &registry(&fixture), Flags::default());

    for report in [gated, admitted] {
        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Refused, "{report:?}");
        let reason = outcome.reason.as_deref().expect("a reason");
        assert!(reason.contains("was dropped in 2506"), "{reason}");
        assert!(reason.contains("version 2603a"), "{reason}");
        assert!(!report.succeeded());
    }
    assert_eq!(
        (fixture.home.read(DOLPHIN), fixture.home.read(GFX)),
        before,
        "SkipIPL, which the install reads, is not written either"
    );
}

#[test]
fn unsetting_a_dropped_key_is_written() {
    let fixture = machine(
        "dolphin-native",
        "dolphin",
        "[\"Dolphin.ini\".Core]\nAudioStretch = { unset = true }\n",
    );

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(DOLPHIN);
    assert!(!text.contains("AudioStretch ="), "{text}");
    assert!(
        text.contains("AudioStretchMaxLatency = 80"),
        "only that key"
    );
}

#[test]
fn a_name_is_refused_where_the_installs_version_cannot_be_read() {
    let fixture = machine(
        "dolphin-legacy",
        "dolphin",
        "[\"GFX.ini\".Settings]\nAspectRatio = \"stretch\"\n",
    );

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().expect("a reason");
    assert!(
        reason.contains("version of dolphin could not be read"),
        "{reason}"
    );
}
