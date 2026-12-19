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

/// A native Cemu and an AppImage, which share one config and one data folder.
fn two_installs(fixture: &Fixture) -> AdapterRegistry {
    fixture.home.path().join("Applications").pipe_image();
    AdapterRegistry::on(Host {
        path: vec![fixture.home.path().join("usr/bin")],
        ..Host::at(fixture.home.path())
    })
    .with_appimage_runtime(std::sync::Arc::new(
        support::appimage::StandIn::new().member("usr/bin/Cemu", b"\0Cemu 2.6\0"),
    ))
}

trait MakeImage {
    fn pipe_image(&self);
}

impl MakeImage for std::path::PathBuf {
    fn pipe_image(&self) {
        fs::create_dir_all(self).expect("create Applications");
        fs::write(self.join("Cemu.AppImage"), "").expect("write the image");
    }
}

#[test]
fn installs_that_share_a_data_folder_have_a_pack_placed_once() {
    let fixture = with_pack("place = [\"Own\"]\n", "Own");
    let source = two_installs(&fixture);
    let own = fixture.home.path().join(PACKS).join("Own");
    // Copied from the pack it replaces, so a second placement would have nothing to copy.
    std::os::unix::fs::symlink(
        own.join("README.txt"),
        fixture
            .home
            .path()
            .join(".config/emukeep/files/Own/kept.txt"),
    )
    .expect("link to the old pack");

    let report = run(&fixture, &source, &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        report.targets[0].changes,
        [Change::Placed { path: own.clone() }]
    );
    assert!(own.join("kept.txt").is_file());
}

#[test]
fn a_pack_that_cannot_be_copied_puts_back_the_ones_placed_before_it() {
    let fixture = with_pack("place = [\"Own\", \"Broken\"]\n", "Own");
    fixture.intent_file("files/Broken/rules.txt", RULES);
    std::os::unix::fs::symlink(
        "nowhere",
        fixture
            .home
            .path()
            .join(".config/emukeep/files/Broken/gone.txt"),
    )
    .expect("a dangling link");
    let source = two_installs(&fixture);
    let before = snapshot(&fixture.home.path().join(PACKS));

    let report = run(&fixture, &source, &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(snapshot(&fixture.home.path().join(PACKS)), before);
}

#[test]
fn a_pack_in_a_subfolder_of_files_is_placed_under_its_own_name() {
    let fixture = with_pack("place = [\"cemu/Fresh\"]\n", "cemu/Fresh");

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let packs = fixture.home.path().join(PACKS);
    assert!(packs.join("Fresh/rules.txt").is_file());
    assert!(!packs.join("cemu").exists());
}

#[test]
fn two_different_folders_of_one_name_are_refused_and_nothing_is_written() {
    let fixture = with_pack("place = [\"a/Fresh\", \"b/Fresh\"]\n", "a/Fresh");
    fixture.intent_file("files/b/Fresh/rules.txt", "[Definition]\nversion = 6\n");
    let before = snapshot(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("second folder"),
        "{report:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_second_folder_of_one_name_is_refused_even_when_the_first_is_already_there() {
    let fixture = with_pack("place = [\"a/Fresh\"]\n", "a/Fresh");
    assert_eq!(applied(&fixture).targets[0].status, Status::Written);
    fixture.intent_file("files/b/Fresh/rules.txt", "[Definition]\nversion = 6\n");
    fixture.intent_file(
        "emulators/cemu.toml",
        "place = [\"a/Fresh\", \"b/Fresh\"]\n",
    );
    let before = snapshot(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(
        reason.contains("a/Fresh") && reason.contains("b/Fresh"),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_linked_graphic_packs_folder_is_staged_beside_what_it_leads_to() {
    let fixture = with_pack("place = [\"Fresh\"]\n", "Fresh");
    let packs = fixture.home.path().join(PACKS);
    let card = tempfile::tempdir().expect("temp dir");
    fs::remove_dir_all(&packs).expect("remove");
    fs::create_dir(card.path().join("packs")).expect("create");
    std::os::unix::fs::symlink(card.path().join("packs"), &packs).expect("link");
    // A folder that cannot be written shows the copy is not made in the data folder.
    let data = packs.parent().expect("the data folder").to_path_buf();
    let writable = fs::metadata(&data).expect("metadata").permissions();
    let mut closed = writable.clone();
    std::os::unix::fs::PermissionsExt::set_mode(&mut closed, 0o555);
    fs::set_permissions(&data, closed).expect("close the data folder");

    let report = applied(&fixture);

    fs::set_permissions(&data, writable).expect("open it again");
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(card.path().join("packs/Fresh/rules.txt").is_file());
    assert_eq!(
        fs::read_dir(card.path()).unwrap().count(),
        1,
        "nothing left behind"
    );
}

#[test]
fn the_flatpak_has_a_pack_placed_and_enabled_in_its_own_folders() {
    let fixture = machine(
        "cemu-flatpak",
        "cemu",
        "place = [\"Fresh\"]\nenable = [\"Fresh\"]\n",
    );
    fixture.intent_file("files/Fresh/rules.txt", RULES);

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let sandbox = fixture.home.path().join(".var/app/info.cemu.Cemu");
    assert!(
        sandbox
            .join("data/Cemu/graphicPacks/Fresh/rules.txt")
            .is_file()
    );
    assert!(
        fs::read_to_string(sandbox.join("config/Cemu/settings.xml"))
            .unwrap()
            .contains("<Entry filename=\"graphicPacks/Fresh/rules.txt\"/>")
    );
    assert!(!fixture.home.path().join(PACKS).exists());
}
