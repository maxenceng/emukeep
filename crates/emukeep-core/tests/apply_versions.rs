//! What the version tables decide before a target is written: a name becomes the install's
//! native value, and a value the install's release does not read refuses the target.

mod support;

use emukeep_core::apply::Status;
use emukeep_core::intent::Aspect;
use support::apply::{Flags, machine, registry, run, run_admitted, run_displayed};
use support::display::Wanted;
use support::doctor::Fixture;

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

/// Replaces `from`, which must be there, in a file of the fixture home.
fn replace_in(fixture: &Fixture, file: &str, from: &str, to: &str) {
    let path = fixture.home.path().join(file);
    let text = std::fs::read_to_string(&path).expect("read the file");
    assert!(text.contains(from), "{from} is not in {text}");
    std::fs::write(&path, text.replace(from, to)).expect("write the file");
}

/// Dolphin's fixture home with its release set to `version`.
fn dolphin_at(version: &str, emulator: &str) -> Fixture {
    let fixture = machine("dolphin-native", "dolphin", emulator);
    replace_in(
        &fixture,
        "usr/share/metainfo/org.DolphinEmu.dolphin-emu.metainfo.xml",
        "version=\"2603a\"",
        &format!("version=\"{version}\""),
    );
    fixture
}

const COMPILATION: &str =
    "[\"GFX.ini\".Settings]\nShaderCompilationMode = \"asynchronous_skip_rendering\"\n";

#[test]
fn dolphin_takes_a_profile_and_a_named_value_at_every_build_of_the_last_release_read() {
    for version in ["2609b", "2612", "2612a", "2612-114"] {
        let fixture = dolphin_at(version, COMPILATION);
        let before = fixture.home.read(GFX);
        let wanted = Wanted::nothing().height(2160).aspect(Aspect::Display);

        let report = run_displayed(
            &fixture,
            &registry(&fixture),
            &[],
            Flags::default(),
            Some(&wanted.matched()),
        );

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Written, "{version}: {report:?}");
        assert!(outcome.warnings.is_empty(), "{version}: {report:?}");
        let after = fixture.home.read(GFX);
        for (key, value) in [
            ("InternalResolution", "5"),
            ("AspectRatio", "3"),
            ("ShaderCompilationMode", "3"),
        ] {
            let line = format!("{key} = {value}");
            assert!(!before.contains(&line), "{line} is there before");
            assert!(after.lines().any(|l| l == line), "{version}: {after}");
        }
    }
}

#[test]
fn dolphin_past_the_last_release_read_refuses_a_name_and_skips_the_render_target() {
    let wanted = Wanted::nothing().height(2160);
    let apply = |emulator: &str| {
        let fixture = dolphin_at("2701", emulator);
        let before = fixture.home.read(GFX);
        let report = run_displayed(
            &fixture,
            &registry(&fixture),
            &[],
            Flags::default(),
            Some(&wanted.matched()),
        );
        (report, before, fixture.home.read(GFX))
    };

    let (named, before, after) = apply(&format!("{COMPILATION}SSAA = true\n"));
    assert_eq!(named.targets[0].status, Status::Refused, "{named:?}");
    let reason = named.targets[0].reason.as_deref().expect("a reason");
    assert!(reason.contains("version 2701"), "{reason}");
    assert_eq!(after, before, "the plain SSAA is not written either");

    let (plain, before, after) = apply("[\"GFX.ini\".Settings]\nSSAA = true\n");
    assert_eq!(plain.targets[0].status, Status::Written, "{plain:?}");
    assert!(
        plain.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("2701") && w.contains("largest resolution")),
        "{plain:?}"
    );
    assert_eq!(after, before.replace("SSAA = False", "SSAA = True"));
}

/// The README and docs/intent.md name these three emulators, and RetroArch as the one whose
/// `target` is still written.
#[test]
fn a_profiles_aspect_is_refused_past_the_last_release_read_and_a_target_is_not() {
    let eden = || {
        let fixture = machine("eden-native", "eden", "");
        let metainfo = "usr/share/metainfo/dev.eden_emu.eden.metainfo.xml";
        replace_in(&fixture, metainfo, "v0.2.1", "v0.2.2");
        fixture
    };
    let retroarch = || {
        let fixture = machine("retroarch-native", "retroarch", "");
        replace_in(&fixture, "usr/bin/retroarch", "1.22.2", "1.23.0");
        fixture
    };
    let apply = |fixture: &Fixture, wanted: &Wanted| {
        let matched = wanted.matched();
        let registry = registry(fixture);
        run_displayed(fixture, &registry, &[], Flags::default(), Some(&matched))
    };

    for fixture in [dolphin_at("2701", ""), eden(), retroarch()] {
        let report = apply(&fixture, &Wanted::nothing().aspect(Aspect::Display));
        assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
        let reason = report.targets[0].reason.as_deref().expect("a reason");
        assert!(reason.contains("has no translation at version"), "{reason}");
    }

    for (fixture, skipped) in [
        (dolphin_at("2701", ""), true),
        (eden(), true),
        (retroarch(), false),
    ] {
        let report = apply(&fixture, &Wanted::nothing().height(2160));
        let outcome = &report.targets[0];
        assert_ne!(outcome.status, Status::Refused, "{report:?}");
        let warned = outcome
            .warnings
            .iter()
            .any(|w| w.contains("the render target is not written"));
        assert_eq!(warned, skipped, "{report:?}");
        let written = format!("{:?}", outcome.changes).to_lowercase();
        assert_eq!(written.contains("resolution"), !skipped, "{report:?}");
    }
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
