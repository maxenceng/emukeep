//! `apply` on the RPCS3 patches fixture home (an excerpt of the patch file RPCS3 downloads): a
//! patch turned on for a game is written to `patch_config.yml` under every hash and version the
//! patch files list it for, the files RPCS3 reads are left byte for byte, and what the intent
//! names is the whole of what is on.

mod support;

use std::fs;

use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, run};
use support::contract::FakeProcesses;
use support::doctor::Fixture;

const CONFIG: &str = ".config/rpcs3";
const PATCH: &str = ".config/rpcs3/patches/patch.yml";
const CHOICE: &str = ".config/rpcs3/patch_config.yml";

fn rpcs3(toml: &str) -> Fixture {
    let fixture = machine("rpcs3-patches", "rpcs3", toml);
    let image = fixture.home.path().join("Applications/rpcs3.AppImage");
    fs::create_dir_all(image.parent().expect("a parent")).expect("dirs");
    fs::write(image, "").expect("write the AppImage stand-in");
    fixture
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

#[test]
fn a_patch_is_enabled_under_every_hash_and_version_that_lists_it_and_the_patch_file_is_not_touched()
{
    let fixture = rpcs3("[game.BLES00335]\nenable = [\"60 FPS\"]\n");
    let shipped = fixture.home.read(PATCH);

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(fixture.home.read(PATCH), shipped);
    assert_eq!(
        fixture.home.read(CHOICE),
        "PPU-499ef508be74e55261bf810e07271147e424cfd0:\n  60 FPS:\n    Fallout 3:\n      BLES00335:\n        01.61:\n          Enabled: true\n\
         PPU-ba9dbb848fd6307475aa956beaef09281199f459:\n  60 FPS:\n    Fallout 3:\n      BLES00335:\n        01.00:\n          Enabled: true\n"
    );
    assert!(outcome.changes.contains(&Change::Enabled {
        game: "BLES00335".to_owned(),
        name: "60 FPS".to_owned()
    }));
    let again = apply(&fixture);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_config_rpcs3_saved_with_no_patch_on_is_replaced_by_the_patches_enabled() {
    let fixture = rpcs3("[game.BLES00335]\nenable = [\"60 FPS\"]\n");
    // yaml-cpp writes an empty map as `{}`, which is what RPCS3 saves once every patch is off.
    fs::write(fixture.home.path().join(CHOICE), "{}\n").expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let written = fixture.home.read(CHOICE);
    assert!(!written.contains("{}"), "{written}");
    assert!(
        written.starts_with("PPU-499ef508be74e55261bf810e07271147e424cfd0:\n  60 FPS:\n"),
        "{written}"
    );
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn a_patch_an_alias_lists_the_game_under_is_found() {
    let fixture = rpcs3("[game.BLUS30982]\nenable = [\"Unlock FPS\", \"God Mode\"]\n");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let choice = fixture.home.read(CHOICE);
    assert_eq!(choice.matches("Enabled: true").count(), 2, "{choice}");
    assert!(choice.contains("BLUS30982:\n        01.15:"), "{choice}");
}

#[test]
fn the_intent_decides_the_whole_set_of_a_game_and_leaves_an_unnamed_game_and_the_values_alone() {
    let fixture = rpcs3("[game.NPUA80706]\nenable = [\"1280x720 Resolution\"]\n");
    let before = "PPU-caef4935039b5cd5fb68999ae67aeff688f3a863:\n  Other:\n    \"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:\n          Enabled: true\n          Configurable Values:\n            Scale:\n              Value: 2\n\
PPU-ba9dbb848fd6307475aa956beaef09281199f459:\n  60 FPS:\n    Fallout 3:\n      BLES00335:\n        01.00:\n          Enabled: true\n";
    fs::write(fixture.home.path().join(CHOICE), before).expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let choice = fixture.home.read(CHOICE);
    // The patch that was on goes off and keeps its values; the other game's stays on.
    assert!(
        choice.contains("Other:\n    \"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:\n          Enabled: false\n          Configurable Values:\n            Scale:\n              Value: 2\n"),
        "{choice}"
    );
    assert!(
        choice.contains("BLES00335:\n        01.00:\n          Enabled: true\n"),
        "{choice}"
    );
    assert!(choice.contains("1280x720 Resolution:"), "{choice}");
    assert_eq!(choice.matches("Enabled: true").count(), 2, "{choice}");
}

#[test]
fn a_patch_file_placed_by_the_same_run_is_read_for_the_patch_to_enable() {
    let fixture =
        rpcs3("[game.NPUA80706]\nplace = [\"NPUA80706_patch.yml\"]\nenable = [\"Show FPS\"]\n");
    fixture.intent_file(
        "files/NPUA80706_patch.yml",
        "Version: 1.2\n\nPPU-0123456789abcdef0123456789abcdef01234567:\n  \"Show FPS\":\n    Games:\n      \"Jak and Daxter: The Precursor Legacy\":\n        NPUA80706: [ 01.00 ]\n    Author: \"me\"\n    Patch Version: 1.0\n    Patch:\n      - [ be32, 0x00000010, 0x60000000 ]\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        fixture
            .home
            .path()
            .join(CONFIG)
            .join("patches/NPUA80706_patch.yml")
            .is_file()
    );
    assert!(
        fixture.home.read(CHOICE).contains("Show FPS:"),
        "{}",
        fixture.home.read(CHOICE)
    );
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn a_name_no_patch_file_lists_for_the_game_is_refused_naming_the_game_and_nothing_is_written() {
    let fixture = rpcs3("[game.BLES00335]\nenable = [\"Max Cash\"]\n");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("BLES00335") && reason.contains("Max Cash"),
        "{reason}"
    );
    assert!(!fixture.home.path().join(CHOICE).exists());
}

#[test]
fn enabling_with_no_game_is_refused() {
    let fixture = rpcs3("enable = [\"60 FPS\"]\n");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("game"), "{reason}");
    assert!(!fixture.home.path().join(CHOICE).exists());
}

#[test]
fn a_running_rpcs3_is_refused_and_nothing_is_written() {
    let mut fixture = rpcs3("[game.BLES00335]\nenable = [\"60 FPS\"]\n");
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(!fixture.home.path().join(CHOICE).exists());
}

#[test]
fn a_patch_file_that_cannot_be_read_is_refused_naming_the_file_and_the_line() {
    let fixture = rpcs3("[game.BLES00335]\nenable = [\"60 FPS\"]\n");
    fs::write(
        fixture.home.path().join(PATCH),
        "Version: 1.2\n\nPPU-aa:\n  \"60 FPS\":\n    Games:\n      \"Fallout 3\":\n        BLES00335: [ 01.61\n",
    )
    .expect("write");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("patch.yml") && reason.contains(":7"),
        "{reason}"
    );
    assert!(!fixture.home.path().join(CHOICE).exists());
}

#[test]
fn the_patch_files_are_placed_by_the_name_rpcs3_reads_and_refused_by_any_other() {
    for (name, accepted) in [
        ("NPUA80706_patch.yml", true),
        ("NP0APOLLO_patch.yml", true),
        ("NPUA8070_patch.yml", false),
        ("patch.yml", false),
        ("imported_patch.yml", false),
        ("mine.yml", false),
        ("npua80706_patch.yml", false),
    ] {
        let fixture = rpcs3(&format!("place = [\"{name}\"]\n"));
        fixture.intent_file(&format!("files/{name}"), "Version: 1.2\n");

        let report = apply(&fixture);

        let status = report.targets[0].status;
        assert_eq!(status == Status::Written, accepted, "{name}: {report:?}");
        if !accepted {
            assert_eq!(status, Status::Refused, "{name}: {report:?}");
        }
    }
}

#[test]
fn a_patch_file_is_placed_in_the_flatpak_sandbox_folder_as_import_finds_it() {
    let fixture = machine(
        "rpcs3-patches",
        "rpcs3",
        "place = [\"NPUA80706_patch.yml\"]\n[game.BLES00335]\nenable = [\"60 FPS\"]\n",
    );
    fixture.intent_file("files/NPUA80706_patch.yml", "Version: 1.2\n");
    let home = fixture.home.path();
    let sandbox = home.join(".var/app/net.rpcs3.RPCS3/config/rpcs3/patches");
    fs::create_dir_all(&sandbox).expect("dirs");
    fs::copy(home.join(PATCH), sandbox.join("patch.yml")).expect("copy");
    fs::create_dir_all(home.join(".local/share/flatpak/app/net.rpcs3.RPCS3/current/active"))
        .expect("deployment");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(sandbox.join("NPUA80706_patch.yml").is_file());
    assert!(
        sandbox
            .parent()
            .expect("config")
            .join("patch_config.yml")
            .is_file()
    );
    assert!(!home.join(CHOICE).exists());
}

#[test]
fn two_different_files_for_one_serial_are_refused_and_the_same_file_twice_is_one() {
    let fixture = rpcs3("place = [\"a/NPUA80706_patch.yml\", \"b/NPUA80706_patch.yml\"]\n");
    fixture.intent_file("files/a/NPUA80706_patch.yml", "Version: 1.2\n");
    fixture.intent_file("files/b/NPUA80706_patch.yml", "Version: 1.2\n\n");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("NPUA80706_patch.yml"), "{reason}");
    assert!(
        !fixture
            .home
            .path()
            .join(CONFIG)
            .join("patches/NPUA80706_patch.yml")
            .exists()
    );

    fixture.intent_file("files/b/NPUA80706_patch.yml", "Version: 1.2\n");
    let report = apply(&fixture);
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
}

#[test]
fn a_patch_file_placed_for_all_games_is_read_for_a_game_that_enables_from_it() {
    let fixture =
        rpcs3("place = [\"NPUA80706_patch.yml\"]\n[game.NPUA80706]\nenable = [\"Show FPS\"]\n");
    fixture.intent_file(
        "files/NPUA80706_patch.yml",
        "Version: 1.2\n\nPPU-0123456789abcdef0123456789abcdef01234567:\n  \"Show FPS\":\n    Games:\n      \"Jak and Daxter: The Precursor Legacy\":\n        NPUA80706: [ 01.00 ]\n    Author: \"me\"\n    Patch Version: 1.0\n    Patch:\n      - [ be32, 0x00000010, 0x60000000 ]\n",
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(fixture.home.read(CHOICE).contains("Show FPS:"));
    assert!(
        fixture
            .home
            .path()
            .join(CONFIG)
            .join("patches/NPUA80706_patch.yml")
            .is_file()
    );
}
