//! `apply` on Ryubing's native fixture home: what `Config.json` takes at the install's version, the
//! types of its keys, the words of its enums and the settings stored as numbers.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run, run_admitted, run_displayed};
use support::display::Wanted;
use support::doctor::{Fixture, snapshot};
use support::ryubing::{CONFIG, build_native as build};

fn ryubing(toml: &str) -> Fixture {
    machine("ryubing-native", "ryubing", toml)
}

fn global(fixture: &Fixture) -> String {
    fixture.home.read(&format!("{CONFIG}/Config.json"))
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

/// Applies `toml` and returns the reason it was refused, after checking nothing was written.
fn refusal(toml: &str) -> String {
    let fixture = ryubing(toml);
    let before = snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before, "nothing is written");
    outcome.reason.clone().expect("a reason")
}

#[test]
fn a_valid_entry_changes_its_line_alone_and_a_second_apply_changes_nothing() {
    let fixture = ryubing(
        "[\"Config.json\"]\nres_scale = 3\naspect_ratio = \"Fixed21x9\"\naudio_volume = 1\nvsync_mode = 1\n",
    );
    let before = global(&fixture);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let after = global(&fixture);
    assert_eq!(
        after,
        before
            .replace("\"res_scale\": 1,", "\"res_scale\": 3,")
            .replace(
                "\"aspect_ratio\": \"Fixed16x9\"",
                "\"aspect_ratio\": \"Fixed21x9\""
            )
            .replace("\"vsync_mode\": 0", "\"vsync_mode\": 1")
    );
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
    assert_eq!(global(&fixture), after);
}

#[test]
fn the_version_key_is_never_changed_and_the_entry_is_refused_with_the_reason() {
    let reason = refusal("[\"Config.json\"]\nversion = 99\n");

    assert!(reason.contains("Config.json › version"), "{reason}");
    assert!(reason.contains("migrates"), "{reason}");
}

#[test]
fn an_unset_on_config_json_is_refused_naming_the_key() {
    let reason = refusal("[\"Config.json\"]\naudio_volume = { unset = true }\n");

    assert!(reason.contains("audio_volume"), "{reason}");
    assert!(reason.contains("cannot be unset"), "{reason}");
}

#[test]
fn text_for_a_bool_and_a_fraction_for_a_whole_number_key_are_refused_naming_the_key() {
    let reason = refusal("[\"Config.json\"]\ndocked_mode = \"yes\"\n");
    assert!(reason.contains("docked_mode"), "{reason}");
    assert!(reason.contains("true or false"), "{reason}");

    let reason = refusal("[\"Config.json\"]\nres_scale = 1.5\n");
    assert!(reason.contains("res_scale"), "{reason}");
    assert!(reason.contains("whole number"), "{reason}");
}

#[test]
fn a_whole_number_on_a_float_key_and_a_fraction_on_one_are_taken() {
    for value in ["1", "0.5"] {
        let fixture = ryubing(&format!("[\"Config.json\"]\naudio_volume = {value}\n"));
        let report = apply(&fixture);
        assert_ne!(
            report.targets[0].status,
            Status::Refused,
            "{value}: {report:?}"
        );
    }
}

#[test]
fn the_four_number_settings_take_the_number_and_a_name_is_refused_as_the_wrong_type() {
    for key in ["vsync_mode", "hide_cursor", "dram_size", "multiplayer_mode"] {
        let fixture = ryubing(&format!("[\"Config.json\"]\n{key} = 2\n"));
        let report = apply(&fixture);
        assert_eq!(
            report.targets[0].status,
            Status::Written,
            "{key}: {report:?}"
        );
        assert!(global(&fixture).contains(&format!("\"{key}\": 2")), "{key}");

        let reason = refusal(&format!("[\"Config.json\"]\n{key} = \"Switch\"\n"));
        assert!(reason.contains(key), "{reason}");
        assert!(reason.contains("whole number"), "{reason}");
    }
}

#[test]
fn a_word_a_checked_version_does_not_have_is_refused_listing_the_words_it_has() {
    let reason = refusal("[\"Config.json\"]\naspect_ratio = \"16:9\"\n");

    assert!(reason.contains("aspect_ratio"), "{reason}");
    assert!(reason.contains("\"16:9\""), "{reason}");
    assert!(reason.contains("Fixed16x9, Fixed16x10"), "{reason}");
}

#[test]
fn a_word_the_version_before_has_and_this_one_does_not_is_refused_at_the_older_one() {
    let fixture = ryubing("[\"Config.json\"]\naudio_backend = \"SDL3\"\n");
    build(&fixture.home, "1.3.3+e2143d4");
    let before = snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("Dummy, OpenAl, SoundIo, SDL2"))
    );
    assert_eq!(snapshot(fixture.home.path()), before);
    // The same entry is fine on 1.4.0.
    build(&fixture.home, "1.4.0+a2b8127");
    assert_ne!(apply(&fixture).targets[0].status, Status::Refused);
}

#[test]
fn a_gamepad_backend_word_is_refused_on_1_3_3_inside_an_input_config_item() {
    let fixture = ryubing("[\"Config.json\".\"input_config/0\"]\nbackend = \"GamepadSDL3\"\n");
    build(&fixture.home, "1.3.3+e2143d4");

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("GamepadSDL2"))
    );
    build(&fixture.home, "1.4.0+a2b8127");
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn the_newest_canary_read_takes_listed_words_and_the_render_target_and_refuses_another_word() {
    let fixture = ryubing(
        "[\"Config.json\"]\naspect_ratio = \"Fixed21x9\"\n[\"Config.json\".hotkeys]\npause = \"F9\"\n",
    );
    build(&fixture.home, "1.4.18+abcdef0");
    let wanted = Wanted::nothing().height(2160).matched();

    let report = run_displayed(
        &fixture,
        &registry(&fixture),
        &[],
        Flags::default(),
        Some(&wanted),
    );

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    // The warnings left are that the games' own files hold other values.
    assert!(
        !outcome
            .warnings
            .iter()
            .any(|w| w.contains("without a check") || w.contains("1.4.18")),
        "{report:?}"
    );
    let text = global(&fixture);
    for held in [
        "\"aspect_ratio\": \"Fixed21x9\"",
        "\"pause\": \"F9\"",
        "\"res_scale\": 2",
    ] {
        assert!(text.contains(held), "{held}: {text}");
    }

    let fixture = ryubing("[\"Config.json\"]\naspect_ratio = \"Fixed48x9\"\n");
    build(&fixture.home, "1.4.18+abcdef0");
    let before = global(&fixture);
    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(global(&fixture), before);
}

#[test]
fn a_word_on_a_newer_or_unknown_version_is_written_with_a_warning() {
    for version in ["1.4.19+abcdef0", "1.4.30+abcdef0", "1.2.0+abcdef0"] {
        let fixture = ryubing("[\"Config.json\"]\naspect_ratio = \"Fixed48x9\"\n");
        build(&fixture.home, version);

        let report = apply(&fixture);

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Written, "{version}: {report:?}");
        assert!(global(&fixture).contains("\"aspect_ratio\": \"Fixed48x9\""));
        assert!(
            outcome
                .warnings
                .iter()
                .any(|w| w.contains("aspect_ratio") && w.contains("Fixed48x9")),
            "{version}: {:?}",
            outcome.warnings
        );
    }
}

#[test]
fn an_executable_with_no_version_writes_a_word_with_a_warning_too() {
    let fixture = ryubing("[\"Config.json\"]\naspect_ratio = \"Fixed48x9\"\n");
    std::fs::write(fixture.home.path().join("usr/bin/ryujinx"), b"\x7fELF").expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("unknown version"))
    );
}

#[test]
fn a_key_the_file_lacks_is_written_with_a_warning_naming_the_key_and_the_file() {
    let fixture = ryubing("[\"Config.json\"]\nsome_newer_key = true\n");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert!(global(&fixture).contains("\"some_newer_key\": true"));
    let file = fixture.home.path().join(CONFIG).join("Config.json");
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("some_newer_key") && w.contains(&file.display().to_string())),
        "{:?}",
        outcome.warnings
    );
}

#[test]
fn a_key_the_file_holds_gets_no_missing_key_warning() {
    let fixture = ryubing("[\"Config.json\"]\naudio_volume = 1\n");

    let report = apply(&fixture);

    assert!(
        report.targets[0].warnings.is_empty(),
        "{:?}",
        report.targets[0].warnings
    );
}

#[test]
fn a_key_of_another_json_type_than_the_file_holds_is_refused_when_the_key_is_not_known() {
    let fixture = ryubing("[\"Config.json\"]\nsome_newer_key = true\n");
    let path = fixture.home.path().join(CONFIG).join("Config.json");
    let text = std::fs::read_to_string(&path).expect("read");
    std::fs::write(
        &path,
        text.replacen("{\n", "{\n  \"some_newer_key\": \"text\",\n", 1),
    )
    .expect("write");

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("some_newer_key"))
    );
}

#[test]
fn a_config_that_is_not_there_is_not_found_and_nothing_is_created() {
    let fixture = ryubing("[\"Config.json\"]\nres_scale = 2\n");
    let file = fixture.home.path().join(CONFIG).join("Config.json");
    std::fs::remove_file(&file).expect("remove");

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_ne!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(!file.exists());
}

#[test]
fn a_whole_number_past_what_the_setting_holds_is_refused() {
    let reason = refusal("[\"Config.json\"]\ngdb_stub_port = 70000\n");
    assert!(reason.contains("0 to 65535"), "{reason}");
    let reason = refusal("[\"Config.json\"]\nres_scale = 5000000000\n");
    assert!(reason.contains("res_scale"), "{reason}");
}

#[test]
fn a_fraction_on_a_pads_whole_number_is_refused() {
    let reason = refusal("[\"Config.json\".\"input_config/0/motion\"]\nsensitivity = 1.5\n");
    assert!(reason.contains("whole number"), "{reason}");
}

#[test]
fn a_hotkey_takes_a_key_of_the_keyboard_and_another_word_is_refused() {
    let reason = refusal("[\"Config.json\".hotkeys]\npause = \"NotAKey\"\n");
    assert!(reason.contains("hotkeys"), "{reason}");
    assert!(reason.contains("Escape"), "{reason}");

    let fixture = ryubing("[\"Config.json\".hotkeys]\npause = \"F9\"\n");
    let outcome = &apply(&fixture).targets[0];
    assert_eq!(outcome.status, Status::Written, "{outcome:?}");
    assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
}

#[test]
fn a_pads_word_that_is_not_listed_is_written_with_a_warning() {
    let fixture = ryubing("[\"Config.json\".\"input_config/0\"]\ncontroller_type = \"Handheld\"\n");

    let outcome = &apply(&fixture).targets[0];

    assert_eq!(outcome.status, Status::Written, "{outcome:?}");
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("controller_type") && w.contains("without a check")),
        "{:?}",
        outcome.warnings
    );
}

#[test]
fn a_newer_build_whose_file_holds_another_type_is_believed_and_a_checked_one_is_not() {
    for (version, status) in [
        ("1.4.30+abcdef0", Status::Written),
        ("1.4.0+a2b8127", Status::Refused),
    ] {
        let fixture = ryubing("[\"Config.json\"]\nvsync_mode = \"Unbounded\"\n");
        build(&fixture.home, version);
        let path = fixture.home.path().join(CONFIG).join("Config.json");
        let text = std::fs::read_to_string(&path).expect("read");
        std::fs::write(
            &path,
            text.replace("\"vsync_mode\": 0", "\"vsync_mode\": \"Switch\""),
        )
        .expect("write");

        let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

        assert_eq!(report.targets[0].status, status, "{version}: {report:?}");
    }
}

#[test]
fn what_doctor_finds_refused_stops_apply_and_a_warning_is_given_once() {
    let fixture = ryubing("[\"Config.json\"]\naspect_ratio = \"16:9\"\n");
    let before = snapshot(fixture.home.path());
    let report = apply(&fixture);
    assert_ne!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(format!("{report:?}").contains("Fixed16x9"), "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);

    let fixture = ryubing("[\"Config.json\"]\nsome_newer_key = true\n");
    let outcome = &apply(&fixture).targets[0];
    let said = outcome
        .warnings
        .iter()
        .filter(|w| w.contains("some_newer_key"))
        .count();
    assert_eq!(said, 1, "{:?}", outcome.warnings);
}
