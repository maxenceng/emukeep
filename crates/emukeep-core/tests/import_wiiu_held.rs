//! A Cemu that runs holds Wii U items in the watch folder, whole: a title it has open must not be
//! replaced under it. So does ES-DE, which writes its game lists over a new entry when it quits. A machine with no Cemu holds nothing: an image still imports, and a folder
//! fails with the reason.

mod support;

use emukeep_core::import::pass::Importer;
use support::ps3::Running;
use support::wiiu::WiiuHome;

fn held(home: &WiiuHome, running: Vec<&'static str>) -> Option<String> {
    home.importer_with(Box::new(Running(running))).held()
}

#[test]
fn nothing_running_holds_nothing_and_cemu_running_holds_the_items() {
    let home = WiiuHome::new();

    assert_eq!(held(&home, Vec::new()), None);
    assert_eq!(
        held(&home, vec!["Cemu"]).as_deref(),
        Some("Cemu is running")
    );
    assert_eq!(
        held(&home, vec!["cemu"]).as_deref(),
        Some("Cemu is running")
    );
}

#[test]
fn es_de_running_holds_the_items() {
    let home = WiiuHome::new();

    assert_eq!(
        held(&home, vec!["es-de"]).as_deref(),
        Some("ES-DE is running")
    );
}

#[test]
fn a_machine_with_no_cemu_holds_nothing() {
    let home = WiiuHome::new();
    home.without_cemu();

    assert_eq!(held(&home, Vec::new()), None);
}
