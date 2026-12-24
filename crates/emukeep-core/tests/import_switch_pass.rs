//! The Switch importer inside the import pass: what becomes of the source of a file that was
//! imported, replaced an update, was already in the library or failed. Fixture homes and a fake
//! `7z`.

mod support;

use emukeep_core::import::pass::{Importers, Report};
use emukeep_core::import::switch::SwitchImporter;
use emukeep_testkit::switch;
use support::pass::{Rig, fake_7z};
use support::switch::{SwitchHome, options};

const UPDATE: &str = "Game [0100AAAA00000800]";

/// A download holding `bytes`, last changed an hour ago.
fn put(rig: &Rig, name: &str, bytes: &[u8]) {
    let path = rig.put("switch", name, "");
    std::fs::write(&path, bytes).expect("write");
    support::pass::changed_at(
        &path,
        support::pass::start() - std::time::Duration::from_secs(3600),
    );
}

fn run(rig: &Rig) -> (Report, SwitchHome) {
    let home = SwitchHome::in_home(&rig.home());
    let importers =
        Importers::none().with("switch", SwitchImporter::new(home.registry(), options()));
    (rig.go().importers(importers).run(), home)
}

#[test]
fn a_newer_update_replaces_the_old_one_which_goes_to_the_trash() {
    let rig = Rig::new();
    let home = SwitchHome::in_home(&rig.home());
    home.write(&format!("eden-content/{UPDATE}[v65536].nsp"), "old");
    put(&rig, &format!("{UPDATE}[v131072].nsp"), &switch::nsp(None));

    let (report, home) = run(&rig);

    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(
        home.names("eden-content"),
        [format!("{UPDATE}[v131072].nsp")]
    );
    assert_eq!(rig.trashed(), [format!("{UPDATE}[v65536].nsp")]);
    assert!(rig.names("Downloads/switch").is_empty());
    assert!(rig.log().contains("was replaced by"), "{}", rig.log());
}

#[test]
fn a_file_already_in_the_library_is_skipped_and_its_source_goes_to_the_trash() {
    let rig = Rig::new();
    let home = SwitchHome::in_home(&rig.home());
    home.write("roms/switch/Game [0100AAAA00000000].nsp", "held");
    put(&rig, "Game [0100AAAA00000000].nsp", &switch::nsp(None));

    let (report, _) = run(&rig);

    assert_eq!(report.skipped.len(), 1, "{report:?}");
    assert_eq!(rig.trashed(), ["Game [0100AAAA00000000].nsp"]);
}

#[test]
fn a_truncated_nsp_goes_to_the_failed_folder_with_its_reason() {
    let rig = Rig::new();
    let whole = switch::nsp(None);
    put(&rig, "Cut.nsp", &whole[..whole.len() - 2]);

    let (report, home) = run(&rig);

    assert_eq!(rig.failed("switch"), ["Cut.nsp"]);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(
        report.failed[0].reason.contains("past the end of the file"),
        "{report:?}"
    );
    assert!(home.names("roms/switch").is_empty());
}

#[test]
fn an_update_with_no_version_warns_in_the_log_and_the_notification() {
    let rig = Rig::new();
    let home = SwitchHome::in_home(&rig.home());
    home.write(&format!("eden-content/{UPDATE}[v65536].nsp"), "old");
    put(&rig, &format!("{UPDATE}.nsp"), &switch::nsp(None));
    let importers =
        Importers::none().with("switch", SwitchImporter::new(home.registry(), options()));
    let go = rig.go().importers(importers);

    let report = go.run();

    assert_eq!(report.warnings.len(), 1, "{report:?}");
    assert!(rig.log().contains("warn  "), "{}", rig.log());
    let notes = go.notes.as_ref().expect("notifications").0.borrow();
    assert!(notes[0].2.contains("no version"), "{notes:?}");
    assert_eq!(home.names("eden-content").len(), 2, "both kept");
}

#[test]
fn a_game_in_an_archive_is_imported_and_the_archive_goes_to_the_trash() {
    let rig = Rig::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsp = tools.path().join("nsp");
    std::fs::write(&nsp, switch::nsp(None)).expect("write");
    let extra = format!(
        "/bin/cat {} > \"$out/Packed [0100AAAA00000000].nsp\"",
        nsp.display()
    );
    let seven = fake_7z(tools.path(), &extra);
    rig.put("switch", "Packed.7z", "");
    let home = SwitchHome::in_home(&rig.home());
    let importers =
        Importers::none().with("switch", SwitchImporter::new(home.registry(), options()));

    let report = rig
        .go()
        .importers(importers)
        .extractor(&seven.program)
        .run();

    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(home.names("roms/switch"), ["Packed [0100AAAA00000000].nsp"]);
    assert_eq!(rig.trashed(), ["Packed.7z"]);
    assert!(
        rig.names("Downloads/switch").is_empty(),
        "no scratch folder is left"
    );
}
