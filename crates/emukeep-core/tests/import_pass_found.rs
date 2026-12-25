//! What the pass does with the answers an importer can give beyond importing: a warning, and a
//! file in the library that an import made redundant.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::import::pass::{Found, Importer, Importers};
use support::pass::Rig;

/// Answers what it was given, whatever it is asked.
struct Scripted(Vec<Found>);

impl Importer for Scripted {
    fn import(&self, _: &Path, _: &str, _: &dyn Fn() -> bool) -> Vec<Found> {
        self.0.clone()
    }
}

fn importing(found: Vec<Found>) -> Importers {
    Importers::none().with("switch", Scripted(found))
}

#[test]
fn a_file_the_import_made_redundant_goes_to_the_trash_and_is_logged() {
    let rig = Rig::new();
    rig.put("switch", "Update_v2.nsp", "new");
    let old: PathBuf = rig.path("library/Update_v1.nsp");
    fs::create_dir_all(old.parent().expect("a parent")).expect("library");
    fs::write(&old, "old").expect("old file");

    let report = rig
        .go()
        .importers(importing(vec![
            Found::Imported("imported Update_v2.nsp".to_owned()),
            Found::Superseded {
                path: old.clone(),
                by: "Update_v2.nsp".to_owned(),
            },
        ]))
        .run();

    assert_eq!(report.done, ["imported Update_v2.nsp"]);
    assert!(!old.exists(), "taken out of the library");
    assert!(rig.trashed().contains(&"Update_v1.nsp".to_owned()));
    assert!(
        rig.log()
            .contains("Update_v1.nsp was replaced by Update_v2.nsp"),
        "{}",
        rig.log()
    );
}

#[test]
fn a_warning_is_logged_reported_and_said_in_the_notification() {
    let rig = Rig::new();
    rig.put("switch", "Update.nsp", "new");
    let go = rig.go().importers(importing(vec![
        Found::Imported("imported Update.nsp".to_owned()),
        Found::Warning("Update.nsp has no version: both files are kept".to_owned()),
    ]));

    let report = go.run();

    assert_eq!(report.done, ["imported Update.nsp"]);
    assert_eq!(
        report.warnings,
        ["Update.nsp has no version: both files are kept"]
    );
    assert!(
        rig.log().contains("warn  Update.nsp has no version"),
        "{}",
        rig.log()
    );
    let notes = go.notes.as_ref().expect("notifications").0.borrow();
    assert!(
        notes[0]
            .2
            .contains("Update.nsp has no version: both files are kept"),
        "{notes:?}"
    );
}

#[test]
fn a_failure_next_to_a_warning_still_sends_the_whole_item_to_the_failed_folder() {
    let rig = Rig::new();
    let path = rig.put("switch", "Broken.nsp", "bytes");

    rig.go()
        .importers(importing(vec![
            Found::Warning("a word".to_owned()),
            Found::Failed {
                path,
                reason: "truncated".to_owned(),
            },
        ]))
        .run();

    assert_eq!(rig.failed("switch"), ["Broken.nsp"]);
}
