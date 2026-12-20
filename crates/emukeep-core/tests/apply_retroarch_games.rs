//! `apply` of RetroArch's per-game entries: several files for one game in one run, new files
//! that start as a copy, the core's entries following, and what is put back when a save fails.

mod support;

use emukeep_core::adapters::{AdapterRegistry, OpenFile};
use emukeep_core::apply::Status;
use emukeep_core::intent::NativeKey;
use support::apply::{Flags, machine, registry, run, run_admitted};
use support::doctor::{Fixture, snapshot};
use support::hooks::{Forgetting, Hooking, unsavable};
use support::retroarch::CONFIG;

const FLYCAST: &str = "config/Flycast";

fn retroarch(toml: &str) -> Fixture {
    machine("retroarch-native", "retroarch", toml)
}

fn read(fixture: &Fixture, relative: &str) -> String {
    fixture.home.read(&format!("{CONFIG}/{relative}"))
}

fn exists(fixture: &Fixture, relative: &str) -> bool {
    fixture.home.path().join(CONFIG).join(relative).exists()
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

const TWO_FILES: &str = "[game.\"Jet Set\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n\
                         [game.\"Jet Set\".\"Flycast.opt\"]\nreicast_texupscale = \"4\"\n";

#[test]
fn a_game_with_entries_in_two_files_has_both_written_in_one_run() {
    let fixture = retroarch(TWO_FILES);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, &format!("{FLYCAST}/Jet Set.cfg")),
        "video_vsync = \"true\"\n",
        "a new override holds only the entries"
    );
    let options = read(&fixture, &format!("{FLYCAST}/Jet Set.opt"));
    assert_eq!(
        options,
        read(&fixture, &format!("{FLYCAST}/Flycast.opt"))
            .replace("reicast_texupscale = \"1\"", "reicast_texupscale = \"4\""),
        "a new options file is the core's with the entry on top"
    );
}

#[test]
fn a_second_apply_of_the_same_game_changes_nothing() {
    let fixture = retroarch(TWO_FILES);
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
    let once = snapshot(fixture.home.path());

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), once);
}

#[test]
fn a_games_file_that_exists_keeps_everything_but_the_keys_the_intent_names() {
    let fixture = retroarch("[game.\"Crazy Taxi\".\"Flycast.opt\"]\nreicast_texupscale = \"3\"\n");
    let before = read(&fixture, &format!("{FLYCAST}/Crazy Taxi.opt"));

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, &format!("{FLYCAST}/Crazy Taxi.opt")),
        before.replace("reicast_texupscale = \"1\"", "reicast_texupscale = \"3\"")
    );
}

#[test]
fn a_new_remaps_file_is_a_copy_of_the_cores_remaps() {
    let fixture = retroarch("[game.\"Jet Set\".\"Flycast.rmp\"]\ninput_player1_btn_b = \"5\"\n");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, "config/remaps/Flycast/Jet Set.rmp"),
        "input_player1_btn_a = \"1\"\ninput_player1_btn_b = \"5\"\n"
    );
}

#[test]
fn a_core_wide_entry_follows_into_the_game_file_unless_the_game_sets_the_key() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\nreicast_texupscale = \"4\"\n\
         [game.\"Crazy Taxi\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = read(&fixture, &format!("{FLYCAST}/Crazy Taxi.opt"));
    assert!(
        game.contains("reicast_internal_resolution = \"1920x1440\""),
        "follows: {game}"
    );
    assert!(
        game.contains("reicast_texupscale = \"2\""),
        "the game's own wins: {game}"
    );
    assert!(game.contains("reicast_threaded_rendering"), "kept: {game}");
    let core = read(&fixture, &format!("{FLYCAST}/Flycast.opt"));
    assert!(core.contains("reicast_texupscale = \"4\""), "{core}");
}

#[test]
fn a_game_the_intent_has_no_entries_in_that_kind_for_is_not_given_the_core_wide_entry() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n\
         [game.\"Jet Set\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(!exists(&fixture, &format!("{FLYCAST}/Jet Set.opt")));
}

#[test]
fn other_games_files_are_never_written_and_one_that_blocks_a_core_wide_entry_is_named() {
    let fixture = retroarch("[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n");
    let taxi = read(&fixture, &format!("{FLYCAST}/Crazy Taxi.opt"));
    let racing = read(&fixture, &format!("{FLYCAST}/Dreamcast Racing.opt"));

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(read(&fixture, &format!("{FLYCAST}/Crazy Taxi.opt")), taxi);
    assert_eq!(
        read(&fixture, &format!("{FLYCAST}/Dreamcast Racing.opt")),
        racing
    );
    let named: Vec<&String> = outcome
        .warnings
        .iter()
        .filter(|w| w.contains("reicast_internal_resolution"))
        .collect();
    assert_eq!(named.len(), 2, "{:?}", outcome.warnings);
    assert!(named[0].contains("Crazy Taxi.opt"), "{named:?}");
    assert!(named[1].contains("Dreamcast Racing.opt"), "{named:?}");
}

#[test]
fn a_file_the_run_writes_is_not_warned_about() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n\
         [game.\"Crazy Taxi\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n",
    );

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert!(
        !warnings.iter().any(|w| w.contains("Crazy Taxi.opt")),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| w.contains("Dreamcast Racing.opt")),
        "{warnings:?}"
    );
}

#[test]
fn a_save_that_fails_restores_the_games_other_files_and_deletes_the_ones_the_run_created() {
    let fixture = retroarch(&format!(
        "[game.\"Crazy Taxi\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n{}",
        TWO_FILES
    ));
    let before = snapshot(fixture.home.path());
    let blocked = fixture.home.path().join("blocker");
    std::fs::write(&blocked, "a file").expect("write");
    let source = Hooking::new(
        AdapterRegistry::on(emukeep_core::adapters::Host {
            path: vec![fixture.home.path().join("usr/bin")],
            ..emukeep_core::adapters::Host::at(fixture.home.path())
        }),
        move |file, open| {
            // `Jet Set`'s options file is the last of the games' files to be saved.
            if file == "Flycast.opt" && open.path.ends_with("Jet Set.opt") {
                unsavable(open, &blocked)
            } else {
                open
            }
        },
    );

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("restored")),
        "{outcome:?}"
    );
    assert!(
        !exists(&fixture, &format!("{FLYCAST}/Jet Set.cfg")),
        "created, so deleted"
    );
    assert!(!exists(&fixture, &format!("{FLYCAST}/Jet Set.opt")));
    let after: Vec<_> = snapshot(fixture.home.path())
        .into_iter()
        .filter(|(path, _)| !path.ends_with("blocker"))
        .collect();
    let before: Vec<_> = before
        .into_iter()
        .filter(|(path, _)| !path.ends_with("blocker"))
        .collect();
    assert_eq!(after, before, "every other file is as it was");
}

#[test]
fn a_game_whose_override_is_ignored_refuses_the_whole_target_and_writes_nothing() {
    let fixture = retroarch(TWO_FILES);
    support::retroarch::set_in_config(&fixture.home, "auto_overrides_enable", "false");
    let before = snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_file_that_blocks_a_core_wide_entry_is_named_on_every_run() {
    let fixture = retroarch("[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n");
    let first = apply(&fixture).targets[0].warnings.clone();

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(!first.is_empty());
    assert_eq!(report.targets[0].warnings, first);
}

#[test]
fn a_file_without_the_key_blocks_a_core_wide_entry_and_one_with_the_same_value_does_not() {
    let fixture = retroarch("[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n");
    let folder = fixture.home.path().join(CONFIG).join(FLYCAST);
    std::fs::write(folder.join("Crazy Taxi.opt"), "other = \"1\"\n").expect("write");
    std::fs::write(
        folder.join("Dreamcast Racing.opt"),
        "reicast_internal_resolution = \"1920x1440\"\n",
    )
    .expect("write");

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert!(
        warnings.iter().any(|w| w.contains("Crazy Taxi.opt")),
        "{warnings:?}"
    );
    assert!(
        !warnings.iter().any(|w| w.contains("Dreamcast Racing.opt")),
        "{warnings:?}"
    );
}

#[test]
fn a_folder_file_the_intent_names_is_not_warned_about_once_it_holds_its_own_value() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n\
         [\"Flycast/Dreamcast Racing.opt\"]\nreicast_internal_resolution = \"640x480\"\n",
    );
    apply(&fixture);

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert!(
        !warnings.iter().any(|w| w.contains("Dreamcast Racing.opt")),
        "{warnings:?}"
    );
}

#[test]
fn a_game_file_retroarch_does_not_read_blocks_nothing() {
    let fixture = retroarch("[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n");
    support::retroarch::set_in_config(&fixture.home, "game_specific_options", "false");

    let report = apply(&fixture);

    assert!(report.targets[0].warnings.is_empty(), "{report:?}");
}

#[test]
fn a_game_file_its_own_override_makes_retroarch_ignore_blocks_nothing() {
    let fixture = retroarch("[\"Flycast.opt\"]\nreicast_internal_resolution = \"1920x1440\"\n");
    let folder = fixture.home.path().join(CONFIG).join(FLYCAST);
    let text = "game_specific_options = \"false\"\n";
    std::fs::write(folder.join("Crazy Taxi.cfg"), text).expect("write");

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("Dreamcast Racing.opt"), "{warnings:?}");
}

#[test]
fn a_new_options_file_warns_of_the_files_that_may_be_its_folders() {
    let fixture = retroarch("[game.\"Jet Set\".\"Flycast.opt\"]\nreicast_texupscale = \"4\"\n");

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    for part in ["Jet Set.opt", "Crazy Taxi.opt", "Dreamcast Racing.opt"] {
        assert!(warnings[0].contains(part), "{part}: {warnings:?}");
    }
    assert!(!warnings[0].contains("Flycast.opt,"), "{warnings:?}");

    let again = apply(&fixture);
    assert!(
        again.targets[0].warnings.is_empty(),
        "the file is there now: {again:?}"
    );
}

#[test]
fn a_new_file_does_not_warn_of_the_intents_other_games_or_for_an_override() {
    let fixture = retroarch(
        "[game.\"Jet Set\".\"Flycast.opt\"]\nreicast_texupscale = \"4\"\n\
         [game.\"Jet Set\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n\
         [game.\"Crazy Taxi\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n\
         [game.\"Dreamcast Racing\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(report.targets[0].warnings.is_empty(), "{report:?}");
}

#[test]
fn a_game_called_like_a_folder_or_its_core_is_refused_when_both_name_the_file() {
    for (toml, both) in [
        (
            "[\"Flycast/Jet Set.cfg\"]\nvideo_fullscreen = \"false\"\n\
             [game.\"Jet Set\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n",
            ["`Flycast/Jet Set.cfg`", "game `Jet Set`"],
        ),
        (
            "[\"Flycast.opt\"]\nreicast_texupscale = \"4\"\n\
             [game.Flycast.\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n",
            ["`Flycast.opt`", "game `Flycast`"],
        ),
    ] {
        let fixture = retroarch(toml);
        let before = snapshot(fixture.home.path());

        let report = apply(&fixture);

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Refused, "{report:?}");
        let reason = outcome.reason.as_deref().expect("a reason");
        for name in both {
            assert!(reason.contains(name), "{name}: {reason}");
        }
        assert_eq!(snapshot(fixture.home.path()), before);
    }
}

#[test]
fn a_games_override_blocks_a_core_wide_one_only_for_a_key_it_holds_with_another_value() {
    let fixture = retroarch("[\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n");
    let folder = fixture.home.path().join(CONFIG).join(FLYCAST);
    for (name, text) in [
        ("Differs", "video_vsync = \"false\"\n"),
        ("Same", "video_vsync = \"true\"\n"),
        ("Silent", "video_smooth = \"true\"\n"),
    ] {
        std::fs::write(folder.join(format!("{name}.cfg")), text).expect("write");
    }

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("Differs.cfg"), "{warnings:?}");
    assert!(warnings[0].contains("video_vsync"), "{warnings:?}");
}

#[test]
fn a_core_wide_unset_follows_into_the_game_file() {
    let fixture = retroarch(
        "[\"Flycast.opt\"]\nreicast_threaded_rendering = { unset = true }\n\
         [game.\"Crazy Taxi\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    for file in ["Flycast.opt", "Crazy Taxi.opt"] {
        let text = read(&fixture, &format!("{FLYCAST}/{file}"));
        assert!(!text.contains("reicast_threaded_rendering"), "{text}");
    }
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn a_value_that_does_not_read_back_puts_back_a_games_old_file_and_deletes_its_new_one() {
    let fixture = retroarch(
        "[game.\"Crazy Taxi\".\"Flycast.cfg\"]\nvideo_vsync = \"true\"\n\
         [game.\"Crazy Taxi\".\"Flycast.opt\"]\nreicast_texupscale = \"3\"\n",
    );
    let before = snapshot(fixture.home.path());
    let source = Hooking::new(registry(&fixture), |file, open| {
        if file == "Flycast.opt" && open.original.contains("reicast_texupscale = \"3\"") {
            OpenFile {
                codec: Box::new(Forgetting {
                    inner: open.codec,
                    key: NativeKey::new("Flycast.opt", None, "reicast_texupscale"),
                }),
                ..open
            }
        } else {
            open
        }
    });

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("reicast_texupscale") && r.contains("restored")),
        "{outcome:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}
