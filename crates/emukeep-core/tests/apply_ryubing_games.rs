//! `apply` of Ryubing's per-game entries: a new game file as a copy of the global config, an
//! existing one changed by its entries only, the global entries following, and what is put back
//! when a save fails.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::OpenFile;
use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::apply::{Change, Status};
use emukeep_core::intent::NativeKey;
use support::appimage::StandIn;
use support::apply::{Flags, machine, registry, run, run_admitted};
use support::doctor::{Fixture, snapshot};
use support::hooks::{Forgetting, Hooking, unsavable};
use support::ryubing::{CONFIG, GAME, OTHER_GAME};

/// A game the fixture has no file for.
const NEW: &str = "01007300020fb000";

fn ryubing(toml: &str) -> Fixture {
    machine("ryubing-native", "ryubing", toml)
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

fn game_toml(id: &str, entries: &str) -> String {
    format!("[game.\"{id}\".\"Config.json\"]\n{entries}")
}

#[test]
fn a_new_game_file_is_a_copy_of_the_global_config_using_its_input_and_then_the_entries() {
    let fixture = ryubing(&game_toml(NEW, "res_scale = 3\n"));
    let global = read(&fixture, "Config.json");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, &format!("games/{NEW}/Config.json")),
        global
            .replace(
                "\"use_input_global_config\": false",
                "\"use_input_global_config\": true"
            )
            .replace("\"res_scale\": 1,", "\"res_scale\": 3,")
    );
    assert_eq!(
        read(&fixture, "Config.json"),
        global,
        "the global file is not touched"
    );
}

#[test]
fn a_new_game_file_copies_the_global_config_as_the_run_leaves_it() {
    let fixture = ryubing(&format!(
        "[\"Config.json\"]\nres_scale = 2\nstart_fullscreen = true\n{}",
        game_toml(NEW, "aspect_ratio = \"Fixed21x9\"\n")
    ));

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = read(&fixture, &format!("games/{NEW}/Config.json"));
    assert!(game.contains("\"res_scale\": 2,"), "{game}");
    assert!(game.contains("\"aspect_ratio\": \"Fixed21x9\""), "{game}");
    assert!(read(&fixture, "Config.json").contains("\"start_fullscreen\": true"));
}

#[test]
fn an_entry_on_use_input_global_config_wins_over_the_copy() {
    let fixture = ryubing(&game_toml(NEW, "use_input_global_config = false\n"));

    apply(&fixture);

    assert!(
        read(&fixture, &format!("games/{NEW}/Config.json"))
            .contains("\"use_input_global_config\": false")
    );
}

#[test]
fn a_game_file_that_exists_keeps_everything_but_the_keys_the_intent_names() {
    let fixture = ryubing(&game_toml(GAME, "res_scale = 4\n"));
    let before = read(&fixture, &format!("games/{GAME}/Config.json"));

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, &format!("games/{GAME}/Config.json")),
        before.replace("\"res_scale\": 2,", "\"res_scale\": 4,")
    );
}

#[test]
fn a_second_apply_changes_nothing() {
    let fixture = ryubing(&format!(
        "[\"Config.json\"]\nscaling_filter = \"Fsr\"\n{}{}",
        game_toml(NEW, "res_scale = 3\n"),
        game_toml(GAME, "res_scale = 4\n")
    ));
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
    let once = snapshot(fixture.home.path());

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), once);
}

#[test]
fn a_global_entry_follows_into_the_game_file_unless_the_game_sets_the_key_or_it_is_global_only() {
    let fixture = ryubing(&format!(
        "[\"Config.json\"]\nscaling_filter = \"Fsr\"\nres_scale = 2\nstart_fullscreen = true\n{}",
        game_toml(GAME, "res_scale = 5\n")
    ));

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = read(&fixture, &format!("games/{GAME}/Config.json"));
    assert!(
        game.contains("\"scaling_filter\": \"Fsr\""),
        "follows: {game}"
    );
    assert!(
        game.contains("\"res_scale\": 5,"),
        "the game's own wins: {game}"
    );
    assert!(
        game.contains("\"start_fullscreen\": false"),
        "a global-only key stays: {game}"
    );
    let global = read(&fixture, "Config.json");
    assert!(global.contains("\"res_scale\": 2,") && global.contains("\"start_fullscreen\": true"));
}

#[test]
fn a_game_the_intent_has_no_entries_for_is_never_written_and_one_holding_another_value_is_named() {
    let fixture = ryubing("[\"Config.json\"]\naspect_ratio = \"Fixed21x9\"\ndocked_mode = false\n");
    let other = read(&fixture, &format!("games/{OTHER_GAME}/Config.json"));
    let game = read(&fixture, &format!("games/{GAME}/Config.json"));

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(
        read(&fixture, &format!("games/{OTHER_GAME}/Config.json")),
        other
    );
    assert_eq!(read(&fixture, &format!("games/{GAME}/Config.json")), game);
    let warnings = &outcome.warnings;
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(
        warnings
            .iter()
            .any(|w| w.contains(&format!("{OTHER_GAME}/Config.json")) && w.contains("aspect_ratio")),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains(&format!("{GAME}/Config.json")) && w.contains("docked_mode")),
        "{warnings:?}"
    );
}

#[test]
fn a_file_the_run_writes_is_not_warned_about() {
    let fixture = ryubing(&format!(
        "[\"Config.json\"]\ndocked_mode = false\n{}",
        game_toml(OTHER_GAME, "res_scale = 2\n")
    ));

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert!(
        !warnings.iter().any(|w| w.contains(OTHER_GAME)),
        "{warnings:?}"
    );
}

#[test]
fn a_game_entry_on_a_global_only_key_is_refused_at_load_naming_the_entry() {
    let fixture = ryubing(&game_toml(GAME, "start_fullscreen = true\n"));
    let report = fixture.examine_with(&registry(&fixture));

    let problems = format!("{:?}", report.intent());

    assert!(problems.contains("start_fullscreen"), "{problems}");
    assert!(problems.contains("global"), "{problems}");
}

#[test]
fn a_save_that_fails_deletes_the_game_file_the_run_created_and_restores_the_rest() {
    let fixture = ryubing(&format!(
        "[\"Config.json\"]\nres_scale = 2\n{}{}",
        game_toml(NEW, "res_scale = 3\n"),
        game_toml(GAME, "res_scale = 4\n")
    ));
    let before = snapshot(fixture.home.path());
    let blocked = fixture.home.path().join("blocker");
    std::fs::write(&blocked, "a file").expect("write");
    let source = Hooking::new(
        AdapterRegistry::on(Host {
            path: vec![fixture.home.path().join("usr/bin")],
            ..Host::at(fixture.home.path())
        }),
        move |_, open| {
            if open.path.ends_with(format!("{GAME}/Config.json")) {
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
        !exists(&fixture, &format!("games/{NEW}/Config.json")),
        "created, so deleted"
    );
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
fn a_config_two_installs_share_is_written_once() {
    let fixture = machine(
        "ryubing-tarball",
        "ryubing",
        &format!(
            "[\"Config.json\"]\nres_scale = 2\n{}",
            game_toml(NEW, "res_scale = 3\n")
        ),
    );
    std::fs::write(
        fixture.home.path().join("Applications/Ryujinx.AppImage"),
        "",
    )
    .expect("write");
    let registry = AdapterRegistry::on(Host {
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    })
    .with_appimage_runtime(Arc::new(StandIn::new().ryubing_release("1.4.0+a2b8127")));

    let report = run(&fixture, &registry, &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    let global = fixture.home.path().join(CONFIG).join("Config.json");
    let writes = outcome
        .changes
        .iter()
        .filter(|change| matches!(change, Change::Keys { path, .. } if *path == global))
        .count();
    assert_eq!(writes, 1, "{:?}", outcome.changes);
    let game = fixture
        .home
        .path()
        .join(CONFIG)
        .join(format!("games/{NEW}/Config.json"));
    let created = outcome
        .changes
        .iter()
        .filter(|change| matches!(change, Change::Keys { path, .. } if *path == game))
        .count();
    assert_eq!(created, 1, "{:?}", outcome.changes);
}

/// `open`, which reads `res_scale` as absent once the run has saved it.
fn forgetting(open: OpenFile) -> OpenFile {
    OpenFile {
        codec: Box::new(Forgetting {
            inner: open.codec,
            key: NativeKey::new("Config.json", None, "res_scale"),
        }),
        ..open
    }
}

#[test]
fn a_game_file_the_run_created_is_deleted_when_it_does_not_read_back() {
    let fixture = ryubing(&game_toml(NEW, "res_scale = 3\n"));
    let before = snapshot(fixture.home.path());
    let source = Hooking::new(registry(&fixture), |_, open| {
        if open.path.ends_with(format!("{NEW}/Config.json")) && !open.original.is_empty() {
            forgetting(open)
        } else {
            open
        }
    });

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    assert!(!exists(&fixture, &format!("games/{NEW}/Config.json")));
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_config_two_installs_share_is_saved_once() {
    let fixture = machine(
        "ryubing-tarball",
        "ryubing",
        "[\"Config.json\"]\nres_scale = 2\n",
    );
    std::fs::write(
        fixture.home.path().join("Applications/Ryujinx.AppImage"),
        "",
    )
    .expect("write");
    let shared = AdapterRegistry::on(Host {
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    })
    .with_appimage_runtime(Arc::new(StandIn::new().ryubing_release("1.4.0+a2b8127")));
    let source = Hooking::new(shared, |_, open| {
        if open.original.contains("\"res_scale\": 2") {
            forgetting(open)
        } else {
            open
        }
    });

    let report = run_admitted(&fixture, &source, Flags::default());

    // The read-back fails, and the reason counts the files that were written.
    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("the 1 file(s) written"), "{reason}");
}

#[test]
fn a_games_folder_that_is_a_link_is_written_through() {
    let fixture = ryubing(&game_toml(NEW, "res_scale = 3\n"));
    let base = fixture.home.path().join(CONFIG);
    let storage = fixture.home.path().join("storage");
    std::fs::rename(base.join("games"), &storage).expect("move");
    std::os::unix::fs::symlink(&storage, base.join("games")).expect("link");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(base.join("games").is_symlink());
    let text = std::fs::read_to_string(storage.join(NEW).join("Config.json")).expect("read");
    assert!(text.contains("\"res_scale\": 3"));
}

#[test]
fn a_global_entry_warns_for_each_file_it_is_written_to_that_lacks_the_key() {
    let fixture = ryubing(&format!(
        "[\"Config.json\"]\nsome_newer_key = true\n{}",
        game_toml(GAME, "res_scale = 2\n")
    ));
    let path = fixture.home.path().join(CONFIG).join("Config.json");
    let text = std::fs::read_to_string(&path).expect("read");
    let holding = text.replacen("{\n", "{\n  \"some_newer_key\": false,\n", 1);
    std::fs::write(&path, holding).expect("write");

    let report = apply(&fixture);

    let lacking: Vec<_> = report.targets[0]
        .warnings
        .iter()
        .filter(|w| w.contains("holds no value for"))
        .collect();
    assert_eq!(lacking.len(), 1, "{lacking:?}");
    assert!(lacking[0].contains(&format!("{GAME}/Config.json")));
}

#[test]
fn text_on_a_number_is_refused_for_a_game_that_has_no_file_yet() {
    let fixture = ryubing(&format!(
        "[game.{NEW}.\"Config.json\"]\nsome_newer_key = \"text\"\n"
    ));
    let path = fixture.home.path().join(CONFIG).join("Config.json");
    let text = std::fs::read_to_string(&path).expect("read");
    let holding = text.replacen("{\n", "{\n  \"some_newer_key\": 1,\n", 1);
    std::fs::write(&path, holding).expect("write");

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(!exists(&fixture, &format!("games/{NEW}/Config.json")));
}
