//! `apply` placing a graphic pack for Cemu: a folder of `files/` written whole as
//! `graphicPacks/<name>/`, and nothing else of Cemu's data touched.

mod support;

use std::fs;
use std::path::Path;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, run};
use support::doctor::{Fixture, snapshot};

const PACKS: &str = ".local/share/Cemu/graphicPacks";
const RULES: &str = "[Definition]\nversion = 7\n";

fn cemu(toml: &str) -> Fixture {
    machine("cemu-native", "cemu", toml)
}

fn with_pack(toml: &str, name: &str) -> Fixture {
    let fixture = cemu(toml);
    fixture.intent_file(&format!("files/{name}/rules.txt"), RULES);
    fixture.intent_file(&format!("files/{name}/shaders/a.txt"), "shader");
    fixture
}

fn applied(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

#[test]
fn a_folder_is_placed_as_a_pack_holding_exactly_what_files_holds_and_the_second_run_changes_nothing()
 {
    let fixture = with_pack("place = [\"Fresh\"]\n", "Fresh");

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let dest = fixture.home.path().join(PACKS).join("Fresh");
    assert_eq!(fs::read_to_string(dest.join("rules.txt")).unwrap(), RULES);
    assert_eq!(
        fs::read_to_string(dest.join("shaders/a.txt")).unwrap(),
        "shader"
    );
    assert!(
        report.targets[0]
            .changes
            .contains(&Change::Placed { path: dest })
    );
    let again = applied(&fixture);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_different_pack_of_that_name_is_replaced_and_the_other_packs_are_never_touched() {
    let fixture = with_pack("place = [\"Own\"]\n", "Own");
    let others = |home: &Path| {
        let mut all = snapshot(home);
        all.retain(|(path, _)| !path.to_string_lossy().contains("graphicPacks/Own/"));
        all
    };
    let before = others(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let own = fixture.home.path().join(PACKS).join("Own");
    assert!(own.join("shaders/a.txt").is_file());
    assert!(
        !own.join("README.txt").exists(),
        "what the folder lacks is not kept"
    );
    // Settings are not part of the placement: only the pack's own files differ.
    assert_eq!(others(fixture.home.path()), before);
}

#[test]
fn a_pack_named_like_a_downloaded_one_is_placed_beside_them_and_never_inside_the_downloaded_folder()
{
    let fixture = with_pack("place = [\"Alpha\"]\n", "Alpha");
    let downloaded = fixture
        .home
        .path()
        .join(PACKS)
        .join("downloadedGraphicPacks/Alpha/rules.txt");
    let before = fs::read_to_string(&downloaded).unwrap();

    applied(&fixture);

    assert_eq!(fs::read_to_string(&downloaded).unwrap(), before);
    assert!(
        fixture
            .home
            .path()
            .join(PACKS)
            .join("Alpha/shaders/a.txt")
            .is_file()
    );
}

#[test]
fn the_downloaded_folder_itself_cannot_be_a_pack_and_nothing_is_written() {
    let fixture = with_pack(
        "place = [\"downloadedGraphicPacks\"]\n",
        "downloadedGraphicPacks",
    );
    let before = snapshot(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("downloadedGraphicPacks")
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_folder_without_a_rules_file_is_refused_and_nothing_is_written() {
    let fixture = cemu("place = [\"Plain\"]\n");
    fixture.intent_file("files/Plain/readme.txt", "no rules");
    let before = snapshot(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(
        reason.contains("Plain") && reason.contains("rules.txt"),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_symlink_at_the_destination_is_replaced_and_what_it_points_at_is_never_written() {
    let fixture = with_pack("place = [\"Fresh\"]\n", "Fresh");
    let elsewhere = tempfile::tempdir().expect("temp dir");
    fs::write(elsewhere.path().join("keep.txt"), "mine").unwrap();
    let dest = fixture.home.path().join(PACKS).join("Fresh");
    std::os::unix::fs::symlink(elsewhere.path(), &dest).unwrap();

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        !fs::symlink_metadata(&dest)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(dest.join("rules.txt").is_file());
    assert_eq!(
        fs::read_dir(elsewhere.path()).unwrap().count(),
        1,
        "nothing was written through the link"
    );
    assert_eq!(
        fs::read_to_string(elsewhere.path().join("keep.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn a_dry_run_lists_the_pack_and_writes_nothing() {
    let fixture = with_pack("place = [\"Fresh\"]\n", "Fresh");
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
    assert!(report.targets[0].changes.contains(&Change::Placed {
        path: fixture.home.path().join(PACKS).join("Fresh")
    }));
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn the_data_folder_follows_xdg_data_home() {
    let fixture = with_pack("place = [\"Fresh\"]\n", "Fresh");
    let elsewhere = fixture.home.path().join("elsewhere");
    let source = AdapterRegistry::on(Host {
        path: vec![fixture.home.path().join("usr/bin")],
        env: [(
            "XDG_DATA_HOME".to_owned(),
            elsewhere.clone().into_os_string(),
        )]
        .into(),
        ..Host::at(fixture.home.path())
    });

    let report = run(&fixture, &source, &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        elsewhere
            .join("Cemu/graphicPacks/Fresh/rules.txt")
            .is_file()
    );
    assert!(!fixture.home.path().join(PACKS).join("Fresh").exists());
}

#[test]
fn a_single_file_as_a_pack_is_refused() {
    let fixture = cemu("place = [\"rules.txt\"]\n");
    fixture.intent_file("files/rules.txt", RULES);

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
}
