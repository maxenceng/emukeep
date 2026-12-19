//! `apply` on Azahar's fixture homes: cheats, mods and textures placed and turned on, and what is
//! put back when it fails.

mod support;

use std::fs;

use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, run};
use support::doctor::{Fixture, snapshot};

const GAME: &str = "0004000000033500";
const DATA: &str = ".local/share/azahar-emu";

fn azahar(toml: &str) -> Fixture {
    machine("azahar-native", "azahar", toml)
}

fn with_files(toml: &str) -> Fixture {
    let fixture = azahar(toml);
    fixture.intent_file(
        "files/cheats/new.txt",
        "[Infinite health]\n00000000 00000000\n[Fly]\n11111111 22222222\n",
    );
    fixture.intent_file("files/mods/Fresh/romfs/new.txt", "new");
    fixture.intent_file(
        "files/textures/Pack/tex1_64x64_2222222222222222_9.png",
        "png",
    );
    fixture
}

#[test]
fn cheats_and_a_mod_are_placed_and_a_cheat_enabled_in_one_run_and_the_second_run_changes_nothing() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"cheats/new.txt\", \"mods/Fresh\"]\nenable = [\"Fly\"]\n"
    ));

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(&format!("{DATA}/cheats/{GAME}.txt")),
        "[Infinite health]\n00000000 00000000\n[Fly]\n*citra_enabled\n11111111 22222222\n"
    );
    assert_eq!(
        fixture
            .home
            .read(&format!("{DATA}/load/mods/{GAME}/romfs/new.txt")),
        "new"
    );
    assert!(
        outcome.changes.contains(&Change::Placed {
            path: fixture
                .home
                .path()
                .join(DATA)
                .join(format!("cheats/{GAME}.txt"))
        })
    );
    assert!(outcome.changes.contains(&Change::Enabled {
        game: GAME.to_owned(),
        name: "Fly".to_owned()
    }));
    let again = run(&fixture, &registry(&fixture), &[], Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_cheat_file_that_ends_as_it_was_is_not_listed_beside_a_setting_that_changes() {
    let content = format!("[game.{GAME}]\nplace = [\"cheats/new.txt\"]\nenable = [\"Fly\"]\n");
    let fixture = with_files(&content);
    run(&fixture, &registry(&fixture), &[], Flags::default());
    fixture.intent_file(
        "emulators/azahar.toml",
        &format!("[\"qt-config.ini\".Renderer]\nframe_limit = 50\n{content}"),
    );

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert!(
        matches!(outcome.changes.as_slice(), [Change::Keys { .. }]),
        "{:?}",
        outcome.changes
    );
}

#[test]
fn textures_left_off_are_placed_with_a_warning_and_a_run_that_turns_them_on_has_none() {
    let off = with_files(&format!("[game.{GAME}]\nplace = [\"textures/Pack\"]\n"));
    let report = run(&off, &registry(&off), &[], Flags::default());
    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert!(
        off.home
            .path()
            .join(DATA)
            .join(format!(
                "load/textures/{GAME}/tex1_64x64_2222222222222222_9.png"
            ))
            .exists()
    );
    assert_eq!(outcome.warnings.len(), 1, "{:?}", outcome.warnings);
    assert!(outcome.warnings[0].contains("custom_textures = true"));

    // The same run turning custom textures on globally, or for the game.
    for toml in [
        format!(
            "[\"qt-config.ini\".Utility]\ncustom_textures = true\n[game.{GAME}]\nplace = [\"textures/Pack\"]\n"
        ),
        format!(
            "[game.{GAME}.\"custom.ini\".Utility]\ncustom_textures = true\n[game.{GAME}]\nplace = [\"textures/Pack\"]\n"
        ),
    ] {
        let on = with_files(&toml);
        let report = run(&on, &registry(&on), &[], Flags::default());
        assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
        assert!(
            report.targets[0].warnings.is_empty(),
            "{toml}: {:?}",
            report.targets[0].warnings
        );
    }
}

#[test]
fn a_dry_run_lists_the_content_and_writes_nothing() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"cheats/new.txt\", \"mods/Fresh\"]\nenable = [\"Fly\"]\n"
    ));
    let before = snapshot(fixture.home.path());

    let report = run(
        &fixture,
        &registry(&fixture),
        &[],
        Flags {
            dry_run: true,
            ..Flags::default()
        },
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_cheat_found_nowhere_refuses_the_target_and_writes_nothing() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"mods/Fresh\"]\nenable = [\"Nowhere\"]\n"
    ));
    let before = snapshot(fixture.home.path());

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(
        reason.contains("Nowhere") && reason.contains(GAME),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn content_with_no_game_refuses_the_target() {
    for toml in [
        "place = [\"mods/Fresh\"]\n",
        "place = [\"cheats/new.txt\"]\n",
    ] {
        let fixture = with_files(toml);

        let report = run(&fixture, &registry(&fixture), &[], Flags::default());

        assert_eq!(
            report.targets[0].status,
            Status::Refused,
            "{toml}: {report:?}"
        );
        assert!(
            report.targets[0]
                .reason
                .as_deref()
                .unwrap()
                .contains("content without a game"),
            "{report:?}"
        );
    }
}

#[test]
fn a_placement_that_fails_after_files_were_saved_puts_the_saved_files_back() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = with_files(&format!(
        "[\"qt-config.ini\".Renderer]\nframe_limit = 50\n[game.{GAME}]\nplace = [\"mods/Fresh\"]\n"
    ));
    let before = snapshot(fixture.home.path());
    // The mods folder cannot take a new folder, so the placement fails once the config is saved.
    let folder = fixture.home.path().join(DATA).join("load/mods");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}
