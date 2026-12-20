//! `apply` on RetroArch's native fixture home: named values and renamed keys by the install's
//! version, the files named after a core, and what the options of a core reach.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run, run_admitted};
use support::doctor::Fixture;
use support::retroarch::{CONFIG, build};

fn retroarch(toml: &str) -> Fixture {
    machine("retroarch-native", "retroarch", toml)
}

fn read(fixture: &Fixture, relative: &str) -> String {
    fixture.home.read(&format!("{CONFIG}/{relative}"))
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

#[test]
fn an_aspect_name_is_written_as_its_index_in_retroarch_cfg_and_in_an_override() {
    let fixture = retroarch(
        "[\"retroarch.cfg\"]\naspect_ratio_index = \"16_9\"\n\
         [\"Flycast.cfg\"]\naspect_ratio_index = \"4_3\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(read(&fixture, "retroarch.cfg").contains("aspect_ratio_index = \"1\"\n"));
    assert_eq!(
        read(&fixture, "config/Flycast/Flycast.cfg"),
        "video_vsync = \"false\"\naspect_ratio_index = \"0\"\n"
    );
}

#[test]
fn core_is_22_and_a_name_the_install_already_holds_keeps_its_bytes() {
    let fixture = retroarch("[\"retroarch.cfg\"]\naspect_ratio_index = \"core\"\n");
    let before = read(&fixture, "retroarch.cfg");
    assert!(before.contains("aspect_ratio_index = \"22\""));

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(read(&fixture, "retroarch.cfg"), before);
}

#[test]
fn a_name_the_table_does_not_have_is_refused_and_nothing_is_written() {
    let fixture = retroarch(
        "[\"retroarch.cfg\"]\nvideo_driver = \"gl\"\naspect_ratio_index = \"widescreen\"\n",
    );
    let before = read(&fixture, "retroarch.cfg");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("widescreen")),
        "{outcome:?}"
    );
    assert_eq!(read(&fixture, "retroarch.cfg"), before);
}

#[test]
fn a_native_integer_on_a_named_key_is_written_and_warned_about() {
    let fixture = retroarch("[\"retroarch.cfg\"]\naspect_ratio_index = 3\n");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert!(read(&fixture, "retroarch.cfg").contains("aspect_ratio_index = \"3\""));
    assert!(
        outcome
            .warnings
            .iter()
            .any(|w| w.contains("aspect_ratio_index")),
        "{:?}",
        outcome.warnings
    );
}

const TURBO: &str = "[\"retroarch.cfg\"]\ninput_turbo_duty_cycle = 6\ninput_turbo_allow_dpad = true\ninput_turbo_button = 2\n";

#[test]
fn the_turbo_keys_are_written_by_their_old_names_before_1_21_0_and_their_new_from_it() {
    for (at, names) in [
        (
            "1.20.0",
            [
                "input_duty_cycle",
                "input_allow_turbo_dpad",
                "input_turbo_default_button",
            ],
        ),
        (
            "1.21.0",
            [
                "input_turbo_duty_cycle",
                "input_turbo_allow_dpad",
                "input_turbo_button",
            ],
        ),
    ] {
        let fixture = retroarch(TURBO);
        build(&fixture.home, at);

        let report = apply(&fixture);

        assert_eq!(
            report.targets[0].status,
            Status::Written,
            "{at}: {report:?}"
        );
        let text = read(&fixture, "retroarch.cfg");
        for name in names {
            assert!(
                text.contains(&format!("{name} = ")),
                "{at}: {name} in {text}"
            );
        }
        let other: &[&str] = if at == "1.20.0" {
            &["input_turbo_duty_cycle"]
        } else {
            &["input_duty_cycle"]
        };
        for name in other {
            assert!(!text.contains(&format!("{name} = ")), "{at}: {name}");
        }
    }
}

#[test]
fn an_old_turbo_name_is_refused_from_1_21_0_and_written_as_it_is_before() {
    let fixture = retroarch("[\"retroarch.cfg\"]\ninput_duty_cycle = 6\n");
    build(&fixture.home, "1.21.0");
    let report = apply(&fixture);
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");

    let fixture = retroarch("[\"retroarch.cfg\"]\ninput_duty_cycle = 6\n");
    build(&fixture.home, "1.20.0");
    let report = apply(&fixture);
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
}

#[test]
fn when_the_version_cannot_be_read_names_are_refused_and_other_native_entries_are_written() {
    let fixture = retroarch("[\"retroarch.cfg\"]\nvideo_driver = \"gl\"\n");
    fs::write(fixture.home.path().join("usr/bin/retroarch"), "\0nothing\0").expect("write");
    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(read(&fixture, "retroarch.cfg").contains("video_driver = \"gl\""));

    let named = retroarch("[\"retroarch.cfg\"]\naspect_ratio_index = \"16_9\"\n");
    fs::write(named.home.path().join("usr/bin/retroarch"), "\0nothing\0").expect("write");
    let before = read(&named, "retroarch.cfg");
    let report = run_admitted(&named, &registry(&named), Flags::default());
    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("version")),
        "{outcome:?}"
    );
    assert_eq!(read(&named, "retroarch.cfg"), before);
}

#[test]
fn a_second_apply_changes_nothing() {
    let fixture = retroarch(
        "[\"retroarch.cfg\"]\naspect_ratio_index = \"16_9\"\n[\"Flycast.opt\"]\nreicast_internal_resolution = \"1280x960\"\n\
         [\"Flycast/Dreamcast Racing.opt\"]\nreicast_texupscale = \"2\"\n",
    );
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
    let once = (
        read(&fixture, "retroarch.cfg"),
        read(&fixture, "config/Flycast/Flycast.opt"),
        read(&fixture, "config/Flycast/Dreamcast Racing.opt"),
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(
        once,
        (
            read(&fixture, "retroarch.cfg"),
            read(&fixture, "config/Flycast/Flycast.opt"),
            read(&fixture, "config/Flycast/Dreamcast Racing.opt"),
        )
    );
}

#[test]
fn a_core_wide_option_follows_into_the_folder_file_the_intent_names_unless_it_sets_the_key() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\nreicast_texupscale = \"4\"\n\
         [\"Flycast/Dreamcast Racing.opt\"]\nreicast_texupscale = \"2\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let core = read(&fixture, "config/Flycast/Flycast.opt");
    assert!(
        core.contains("reicast_internal_resolution = \"1920x1440\""),
        "{core}"
    );
    assert!(core.contains("reicast_texupscale = \"4\""), "{core}");
    let folder = read(&fixture, "config/Flycast/Dreamcast Racing.opt");
    assert!(
        folder.contains("reicast_internal_resolution = \"1920x1440\""),
        "follows: {folder}"
    );
    assert!(
        folder.contains("reicast_texupscale = \"2\""),
        "the folder's own wins: {folder}"
    );
    assert!(
        folder.contains("reicast_threaded_rendering = \"disabled\""),
        "kept: {folder}"
    );
}

#[test]
fn a_new_folder_file_is_the_cores_as_the_run_leaves_it_with_the_folders_own_entries_on_top() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n\
         [\"Flycast/Sports.opt\"]\nreicast_texupscale = \"2\"\n",
    );
    let core_before = read(&fixture, "config/Flycast/Flycast.opt");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let created = read(&fixture, "config/Flycast/Sports.opt");
    assert_eq!(
        created,
        core_before
            .replace("640x480", "1920x1440")
            .replace("reicast_texupscale = \"1\"", "reicast_texupscale = \"2\"")
    );
}

#[test]
fn an_override_that_is_new_holds_only_the_entries() {
    let fixture = retroarch("[\"Flycast/Sports.cfg\"]\nvideo_vsync = \"true\"\n");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, "config/Flycast/Sports.cfg"),
        "video_vsync = \"true\"\n"
    );
}

#[test]
fn a_typo_in_a_core_is_refused_naming_it_and_nothing_is_written() {
    let fixture = retroarch(
        "[\"retroarch.cfg\"]\nvideo_driver = \"gl\"\n[\"Flycats.opt\"]\nreicast_texupscale = \"2\"\n",
    );
    let before = support::doctor::snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("`Flycats`")),
        "{outcome:?}"
    );
    assert_eq!(support::doctor::snapshot(fixture.home.path()), before);
}

#[test]
fn a_core_with_only_an_info_file_and_a_folder_with_no_info_file_are_written_to() {
    let fixture = retroarch(
        "[\"Mupen64Plus-Next.opt\"]\nmupen64plus-43screensize = \"1280x960\"\n\
         [\"dolphin_emu.opt\"]\ndolphin_efb_scale = \"x2 (1280 x 1056)\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, "config/Mupen64Plus-Next/Mupen64Plus-Next.opt"),
        "mupen64plus-43screensize = \"1280x960\"\n"
    );
    assert!(read(&fixture, "config/dolphin_emu/dolphin_emu.opt").contains("x2 (1280 x 1056)"));
}

#[test]
fn a_name_on_a_release_past_the_table_is_refused_and_a_number_is_not() {
    let named = retroarch("[\"retroarch.cfg\"]\naspect_ratio_index = \"16_9\"\n");
    build(&named.home, "1.23.0");
    let before = read(&named, "retroarch.cfg");
    let report = apply(&named);
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(read(&named, "retroarch.cfg"), before);

    let number = retroarch("[\"retroarch.cfg\"]\naspect_ratio_index = 1\n");
    build(&number.home, "1.23.0");
    assert_eq!(apply(&number).targets[0].status, Status::Written);
}
