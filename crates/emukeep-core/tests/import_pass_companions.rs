//! Files that belong beside an item, as a disc key belongs beside its disc image: never handed over
//! alone, handed over with the item, and consumed or failed with it.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use emukeep_core::import::pass::{Found, Importer, Importers, Limits};
use support::pass::Rig;

/// An importer of `.img` files, each with the `.key` of its stem beside it. `Good.img` is
/// imported, `Bad.img` fails naming its key, anything else is not recognised. What it was handed
/// is noted.
struct Images {
    seen: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl Importer for Images {
    fn import(&self, tree: &Path, _: &str, _: &dyn Fn() -> bool) -> Vec<Found> {
        let name = tree
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        self.seen.borrow_mut().push(name.clone());
        match name.as_str() {
            "Good.img" => vec![Found::Imported(name)],
            "Bad.img" => vec![
                Found::Failed {
                    path: tree.to_owned(),
                    reason: "decryption failed".to_owned(),
                },
                Found::Failed {
                    path: tree.with_extension("key"),
                    reason: "decryption failed".to_owned(),
                },
            ],
            _ => Vec::new(),
        }
    }

    fn companions(&self, item: &Path) -> Vec<PathBuf> {
        let key = item.with_extension("key");
        if item.extension().is_some_and(|e| e == "img") && key.exists() {
            vec![key]
        } else {
            Vec::new()
        }
    }
}

fn go(rig: &Rig) -> (emukeep_core::import::pass::Report, Vec<String>) {
    let seen = std::rc::Rc::default();
    let importers = Importers::none().with(
        "ps3",
        Images {
            seen: std::rc::Rc::clone(&seen),
        },
    );
    let report = rig.go().importers(importers).run();
    let seen = seen.borrow().clone();
    (report, seen)
}

#[test]
fn a_companion_is_never_handed_over_alone_and_goes_to_the_trash_with_its_item() {
    let rig = Rig::new();
    rig.put("ps3", "Good.img", "x");
    rig.put("ps3", "Good.key", "k");

    let (report, seen) = go(&rig);

    assert_eq!(seen, ["Good.img"]);
    assert_eq!(report.done.len(), 1);
    assert!(rig.names("Downloads/ps3").is_empty());
    assert_eq!(rig.trashed(), ["Good.img", "Good.key"]);
}

#[test]
fn an_item_that_failed_goes_to_the_failed_folder_with_its_companion() {
    let rig = Rig::new();
    rig.put("ps3", "Bad.img", "x");
    rig.put("ps3", "Bad.key", "k");

    let (report, _) = go(&rig);

    assert_eq!(report.failed.len(), 2, "{report:?}");
    assert_eq!(rig.failed("ps3"), ["Bad.img", "Bad.key"]);
    assert!(report.warnings.is_empty(), "{report:?}");
}

#[test]
fn an_item_waits_while_its_companion_is_not_settled() {
    let rig = Rig::new();
    rig.put("ps3", "Good.img", "x");
    rig.put_aged("ps3", "Good.key", "k", Duration::from_secs(1));
    let seen = std::rc::Rc::default();
    let importers = Importers::none().with(
        "ps3",
        Images {
            seen: std::rc::Rc::clone(&seen),
        },
    );

    // A run given no time to wait makes one pass and stops.
    let report = rig
        .go()
        .importers(importers)
        .limits(Limits {
            run: Duration::ZERO,
            ..Limits::default()
        })
        .run();
    let seen = seen.borrow().clone();

    assert!(seen.is_empty(), "{seen:?}");
    assert!(report.done.is_empty());
    assert_eq!(rig.names("Downloads/ps3"), ["Good.img", "Good.key"]);
}

#[test]
fn a_file_of_the_companion_kind_with_no_item_is_handed_over_as_its_own_item() {
    let rig = Rig::new();
    rig.put("ps3", "Lone.key", "k");

    let (report, seen) = go(&rig);

    assert_eq!(seen, ["Lone.key"]);
    assert_eq!(rig.failed("ps3"), ["Lone.key"]);
    assert_eq!(report.failed.len(), 1);
}

#[test]
fn a_named_item_takes_its_companion_with_it() {
    let rig = Rig::new();
    let image = rig.put("ps3", "Good.img", "x");
    rig.put("ps3", "Good.key", "k");
    let seen = std::rc::Rc::default();
    let importers = Importers::none().with(
        "ps3",
        Images {
            seen: std::rc::Rc::clone(&seen),
        },
    );

    let report = rig.go().importers(importers).paths(&[&image], None).run();

    assert_eq!(report.done.len(), 1);
    assert_eq!(rig.trashed(), ["Good.img", "Good.key"]);
}

#[test]
fn a_companion_named_beside_its_item_goes_with_it_and_not_alone() {
    let rig = Rig::new();
    let image = rig.put("ps3", "Good.img", "x");
    let key = rig.put("ps3", "Good.key", "k");
    let seen = std::rc::Rc::default();
    let importers = Importers::none().with(
        "ps3",
        Images {
            seen: std::rc::Rc::clone(&seen),
        },
    );

    let report = rig
        .go()
        .importers(importers)
        .paths(&[&key, &image], None)
        .run();

    assert_eq!(*seen.borrow(), ["Good.img"]);
    assert_eq!(report.done.len(), 1);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(rig.trashed(), ["Good.img", "Good.key"]);
}
