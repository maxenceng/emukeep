//! The order a pass hands items over in: by name, except that an importer can say an item goes
//! after the rest (a PS4 update goes after its game).

mod support;

use std::path::Path;

use emukeep_core::import::pass::{Found, Importer, Importers};
use support::pass::Rig;

/// Imports every item; `Late` goes after the others whatever its name.
struct Ordered {
    seen: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl Importer for Ordered {
    fn import(&self, tree: &Path, _: &str, _: &dyn Fn() -> bool) -> Vec<Found> {
        let name = tree
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        self.seen.borrow_mut().push(name.clone());
        vec![Found::Imported(name)]
    }

    fn order(&self, item: &Path) -> u8 {
        u8::from(item.file_name().is_some_and(|name| name == "A Late"))
    }
}

#[test]
fn an_item_the_importer_puts_last_is_handed_over_after_the_others_whatever_its_name() {
    let rig = Rig::new();
    rig.put("ps4", "A Late", "x");
    rig.put("ps4", "B", "x");
    rig.put("ps4", "C", "x");
    let seen = std::rc::Rc::default();
    let importers = Importers::none().with(
        "ps4",
        Ordered {
            seen: std::rc::Rc::clone(&seen),
        },
    );

    let report = rig.go().importers(importers).run();

    assert_eq!(report.done.len(), 3);
    assert_eq!(*seen.borrow(), ["B", "C", "A Late"]);
}

#[test]
fn the_same_goes_for_the_paths_import_is_given() {
    let rig = Rig::new();
    let late = rig.put("ps4", "A Late", "x");
    let first = rig.put("ps4", "Z", "x");
    let seen = std::rc::Rc::default();
    let importers = Importers::none().with(
        "ps4",
        Ordered {
            seen: std::rc::Rc::clone(&seen),
        },
    );

    let report = rig
        .go()
        .importers(importers)
        .paths(&[&late, &first], Some("ps4"))
        .run();

    assert_eq!(report.done.len(), 2);
    assert_eq!(*seen.borrow(), ["Z", "A Late"]);
}
