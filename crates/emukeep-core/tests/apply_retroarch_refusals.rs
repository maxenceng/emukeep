//! `apply` refuses files RetroArch would ignore, judged by `retroarch.cfg` and the overrides
//! RetroArch loads over it, as the run leaves them.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run_admitted};
use support::doctor::{Fixture, snapshot};
use support::retroarch::{CONFIG, set_in_config};

const CORE_CFG: &str = "[\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n";
const GAME_CFG: &str = "[game.\"Jet Set\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n";
const CORE_OPT: &str = "[\"Flycast.opt\"]\nreicast_texupscale = \"4\"\n";
const FOLDER_OPT: &str = "[\"Flycast/Sports.opt\"]\nreicast_texupscale = \"4\"\n";
const GAME_OPT: &str = "[game.\"Jet Set\".\"Flycast.opt\"]\nreicast_texupscale = \"4\"\n";
const CORE_RMP: &str = "[\"Flycast.rmp\"]\ninput_player1_btn_a = \"3\"\n";
const GAME_RMP: &str = "[game.\"Jet Set\".\"Flycast.rmp\"]\ninput_player1_btn_a = \"3\"\n";

fn apply(toml: &str, switches: &[(&str, &str)]) -> (Fixture, emukeep_core::apply::Report) {
    let fixture = machine("retroarch-native", "retroarch", toml);
    for (key, value) in switches {
        set_in_config(&fixture.home, key, value);
    }
    let before = snapshot(fixture.home.path());
    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
    if report.targets[0].status == Status::Refused {
        assert_eq!(snapshot(fixture.home.path()), before, "nothing is written");
    }
    (fixture, report)
}

fn refused_naming(toml: &str, switches: &[(&str, &str)], setting: &str) {
    let (_, report) = apply(toml, switches);
    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{toml}: {report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains(setting)),
        "{setting}: {outcome:?}"
    );
}

fn accepted(toml: &str, switches: &[(&str, &str)]) {
    let (_, report) = apply(toml, switches);
    assert_eq!(
        report.targets[0].status,
        Status::Written,
        "{toml}: {report:?}"
    );
}

#[test]
fn an_override_is_refused_when_auto_overrides_are_off_and_accepted_when_the_run_turns_them_on() {
    let off = [("auto_overrides_enable", "false")];
    for toml in [CORE_CFG, GAME_CFG] {
        refused_naming(toml, &off, "auto_overrides_enable");
    }
    accepted(
        &format!("{CORE_CFG}[\"retroarch.cfg\"]\nauto_overrides_enable = true\n"),
        &off,
    );
    // Only the override files are judged by it.
    accepted(CORE_OPT, &off);
}

#[test]
fn a_game_or_folder_options_file_is_refused_when_game_specific_options_are_off() {
    let off = [("game_specific_options", "false")];
    for toml in [GAME_OPT, FOLDER_OPT] {
        refused_naming(toml, &off, "game_specific_options");
    }
    accepted(CORE_OPT, &off);
    accepted(
        &format!("{GAME_OPT}[\"retroarch.cfg\"]\ngame_specific_options = true\n"),
        &off,
    );
}

#[test]
fn the_cores_options_file_is_refused_when_global_core_options_are_on() {
    let on = [("global_core_options", "true")];
    refused_naming(CORE_OPT, &on, "global_core_options");
    accepted(GAME_OPT, &on);
    accepted(
        &format!("{CORE_OPT}[\"retroarch.cfg\"]\nglobal_core_options = false\n"),
        &on,
    );
}

#[test]
fn a_remap_file_is_refused_when_auto_remaps_are_off_or_remaps_are_sorted_by_controller() {
    for switches in [
        [("auto_remaps_enable", "false")],
        [("input_remap_sort_by_controller_enable", "true")],
    ] {
        for toml in [CORE_RMP, GAME_RMP] {
            refused_naming(toml, &switches, switches[0].0);
        }
    }
    accepted(
        &format!("{CORE_RMP}[\"retroarch.cfg\"]\nauto_remaps_enable = true\n"),
        &[("auto_remaps_enable", "false")],
    );
    accepted(
        &format!("{GAME_RMP}[\"retroarch.cfg\"]\ninput_remap_sort_by_controller_enable = false\n"),
        &[("input_remap_sort_by_controller_enable", "true")],
    );
}

#[test]
fn the_reason_says_which_file_and_which_game() {
    let (_, report) = apply(GAME_CFG, &[("auto_overrides_enable", "false")]);
    let reason = report.targets[0].reason.as_deref().expect("a reason");
    assert!(reason.contains("Flycast/Jet Set.cfg"), "{reason}");
    assert!(reason.contains("Jet Set"), "{reason}");
}

#[test]
fn an_entry_the_ignored_file_already_holds_is_refused_too() {
    for (toml, setting, value) in [
        (CORE_CFG, "auto_overrides_enable", "false"),
        (CORE_OPT, "global_core_options", "true"),
        (FOLDER_OPT, "game_specific_options", "false"),
        (CORE_RMP, "auto_remaps_enable", "false"),
    ] {
        let (fixture, report) = apply(toml, &[]);
        assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
        set_in_config(&fixture.home, setting, value);

        let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

        assert_eq!(
            report.targets[0].status,
            Status::Refused,
            "{toml}: {report:?}"
        );
    }
}

#[test]
fn a_run_that_moves_the_folder_its_per_core_files_are_in_is_refused() {
    let moved = "[\"retroarch.cfg\"]\nrgui_config_directory = \"/elsewhere\"\n";
    for toml in [CORE_OPT, GAME_OPT] {
        refused_naming(&format!("{toml}{moved}"), &[], "rgui_config_directory");
    }
    accepted(moved, &[]);
}

/// Applies `toml` with `text` as Flycast's override file `name` on disk.
fn apply_over(toml: &str, name: &str, text: &str, main: &[(&str, &str)]) -> (Status, String) {
    let fixture = machine("retroarch-native", "retroarch", toml);
    for (key, value) in main {
        set_in_config(&fixture.home, key, value);
    }
    let folder = fixture.home.path().join(CONFIG).join("config/Flycast");
    std::fs::write(folder.join(name), text).expect("write");
    let before = snapshot(fixture.home.path());
    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
    let outcome = &report.targets[0];
    if outcome.status == Status::Refused {
        assert_eq!(snapshot(fixture.home.path()), before, "nothing is written");
    }
    (outcome.status, outcome.reason.clone().unwrap_or_default())
}

#[test]
fn a_switch_an_override_sets_wrong_refuses_the_file_naming_that_override() {
    let no_options = "game_specific_options = \"false\"\n";
    let no_remaps = "auto_remaps_enable = \"false\"\n";
    let one_file = "global_core_options = \"true\"\n";
    for (toml, name, text) in [
        (GAME_OPT, "Flycast.cfg", no_options),
        (GAME_OPT, "Jet Set.cfg", no_options),
        (FOLDER_OPT, "Sports.cfg", no_options),
        (CORE_OPT, "Flycast.cfg", one_file),
        (CORE_RMP, "Flycast.cfg", no_remaps),
        (GAME_RMP, "Jet Set.cfg", no_remaps),
    ] {
        let (status, reason) = apply_over(toml, name, text, &[]);
        assert_eq!(status, Status::Refused, "{toml} {name}");
        assert!(reason.contains(&format!("in Flycast/{name}")), "{reason}");
    }
    // Another game's override says nothing of this one.
    let (status, reason) = apply_over(GAME_OPT, "Crazy Taxi.cfg", no_options, &[]);
    assert_eq!(status, Status::Written, "{reason}");
}

#[test]
fn a_switch_off_in_retroarch_cfg_and_on_in_an_override_is_on_unless_overrides_are_not_loaded() {
    let off = ("game_specific_options", "false");
    let on = "game_specific_options = \"true\"\n";
    let (status, reason) = apply_over(GAME_OPT, "Flycast.cfg", on, &[off]);
    assert_eq!(status, Status::Written, "{reason}");

    let none = ("auto_overrides_enable", "false");
    let (status, reason) = apply_over(GAME_OPT, "Flycast.cfg", on, &[off, none]);
    assert_eq!(status, Status::Refused);
    assert!(reason.contains("in retroarch.cfg"), "{reason}");
}

#[test]
fn an_override_entry_of_the_same_run_counts() {
    let sets = |value: &str| {
        format!("{GAME_OPT}[game.\"Jet Set\".\"Flycast.cfg\"]\ngame_specific_options = {value}\n")
    };
    accepted(&sets("true"), &[("game_specific_options", "false")]);
    refused_naming(&sets("false"), &[], "Flycast/Jet Set.cfg");
}
