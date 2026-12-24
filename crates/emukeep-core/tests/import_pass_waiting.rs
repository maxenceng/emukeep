//! What an import pass waits for: an item is touched once it has not changed for more than 20 s
//! and holds no unfinished download; a run goes on while an item is still being written, and
//! stops when none is or after its cap. The clock is a fake, so hours pass in no time.

mod support;

use std::fs;
use std::time::Duration;

use support::pass::{Rig, changed_at, start};

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn an_item_is_left_alone_until_it_has_not_changed_for_more_than_twenty_seconds() {
    let rig = Rig::new();
    rig.put_aged("switch", "Game.ok", "bytes", 10 * SECOND);

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    let seen = go.seen.borrow();
    assert_eq!(seen.len(), 1, "picked up once settled");
    assert_eq!(
        seen[0].2,
        15 * SECOND,
        "at the first pass after the 20 s of rest, which come every 15 s"
    );
    assert_eq!(report.done.len(), 1);
}

#[test]
fn exactly_twenty_seconds_is_not_yet_settled_and_a_longer_rest_is() {
    let rig = Rig::new();
    rig.put_aged("switch", "Edge.ok", "x", 20 * SECOND);
    rig.put_aged("switch", "Rested.ok", "x", 21 * SECOND);

    let go = rig.go().importing(&["switch"]);
    go.run();

    let seen = go.seen.borrow();
    let at = |name: &str| seen.iter().find(|call| call.0 == name).expect("seen").2;
    assert_eq!(at("Rested.ok"), Duration::ZERO, "21 s of rest is enough");
    assert_eq!(at("Edge.ok"), 15 * SECOND, "20 s is not: the next pass");
}

#[test]
fn an_item_that_holds_an_unfinished_download_is_never_touched_and_the_run_does_not_wait_for_a_stale_one()
 {
    let rig = Rig::new();
    rig.put_aged("switch", "Game.nsp.part", "x", Duration::from_secs(7200));
    let folder = rig.watch("switch").join("Pack");
    fs::create_dir_all(&folder).expect("folder");
    fs::write(folder.join("data.crdownload"), "x").expect("file");
    for path in [folder.join("data.crdownload"), folder.clone()] {
        changed_at(&path, start() - Duration::from_secs(7200));
    }
    rig.put_aged("switch", "Whole.ok", "x", Duration::from_secs(7200));
    rig.put_aged("switch", "Whole.ok.aria2", "x", Duration::from_secs(7200));

    let go = rig.go().importing(&["switch"]);
    let report = go.run();

    assert!(go.seen.borrow().is_empty(), "{:?}", go.seen.borrow());
    assert_eq!(go.clock.sleeps(), 0, "nothing is being written: no waiting");
    assert_eq!(
        rig.names("Downloads/switch"),
        ["Game.nsp.part", "Pack", "Whole.ok", "Whole.ok.aria2"]
    );
    assert!(
        report.done.is_empty() && report.failed.is_empty(),
        "{report:?}"
    );
}

#[test]
fn a_run_waits_while_a_download_was_changed_in_the_last_ten_minutes_then_leaves_it() {
    let rig = Rig::new();
    rig.put_aged("switch", "Game.nsp.part", "x", Duration::from_secs(300));

    let go = rig.go().importing(&["switch"]);
    go.run();

    // Changed 300 s before the start: still "being written" until 600 s since the change.
    assert_eq!(go.clock.elapsed(), Duration::from_secs(300));
    assert_eq!(rig.names("Downloads/switch"), ["Game.nsp.part"]);
}

#[test]
fn a_download_that_finishes_while_the_run_waits_is_imported_in_that_run() {
    let rig = Rig::new();
    let part = rig.put_aged("switch", "Game.ok.part", "x", 5 * SECOND);
    let whole = rig.watch("switch").join("Game.ok");
    let go = rig.go().importing(&["switch"]);
    go.clock.on_sleep({
        let (part, whole) = (part.clone(), whole.clone());
        move |now| {
            // At 3 s the download is renamed into place, as a browser does, then left alone.
            if now == start() + 3 * SECOND {
                fs::rename(&part, &whole).expect("finish the download");
                changed_at(&whole, now);
            }
        }
    });

    let report = go.run();

    assert_eq!(report.done, ["imported Game.ok"]);
    assert_eq!(
        go.seen.borrow()[0].2,
        30 * SECOND,
        "the first pass 20 s after it was finished"
    );
}

#[test]
fn a_run_that_keeps_finding_a_download_being_written_stops_at_its_cap() {
    let rig = Rig::new();
    let growing = rig.put_aged("switch", "Huge.nsp", "x", Duration::from_secs(1));
    let go = rig.go().importing(&["switch"]);
    // The download never stops: it is written to at every second that passes.
    go.clock.on_sleep(move |now| changed_at(&growing, now));

    let report = go.run();

    let waited = go.clock.elapsed();
    assert!(
        waited >= Duration::from_secs(6 * 3600) && waited < Duration::from_secs(6 * 3600 + 16),
        "{waited:?}"
    );
    assert!(go.seen.borrow().is_empty(), "never settled, never touched");
    assert_eq!(rig.names("Downloads/switch"), ["Huge.nsp"]);
    assert!(
        rig.log()
            .contains("stopped waiting for downloads still being written"),
        "{}",
        rig.log()
    );
    assert!(report.succeeded());
}

#[test]
fn a_pass_that_imports_something_passes_again_for_what_arrived_meanwhile() {
    let rig = Rig::new();
    rig.put("switch", "A.ok", "x");
    let go = rig.go().importing(&["switch"]);
    let late = rig.watch("switch").join("B.ok");
    let imported = std::cell::Cell::new(false);
    let importers = {
        // The first import is the moment the second download lands, already settled.
        struct Lands(std::path::PathBuf, std::rc::Rc<std::cell::Cell<bool>>);
        impl emukeep_core::import::pass::Importer for Lands {
            fn import(
                &self,
                tree: &std::path::Path,
                _: &str,
                _: &dyn Fn() -> bool,
            ) -> Vec<emukeep_core::import::pass::Found> {
                if !self.1.replace(true) {
                    fs::write(&self.0, "x").expect("arrives");
                    changed_at(&self.0, start() - Duration::from_secs(3600));
                }
                support::pass::found_in(tree)
            }
        }
        let flag = std::rc::Rc::new(imported);
        emukeep_core::import::pass::Importers::none().with("switch", Lands(late, flag))
    };

    let report = go.importers(importers).run();

    assert_eq!(report.done, ["imported A.ok", "imported B.ok"]);
    assert!(rig.names("Downloads/switch").is_empty());
}

#[test]
fn the_empty_file_a_browser_makes_under_the_final_name_waits_for_its_part_file() {
    let rig = Rig::new();
    rig.put_aged("switch", "Game.ok", "", Duration::from_secs(7200));
    rig.put_aged("switch", "Game.ok.part", "x", Duration::from_secs(7200));

    let go = rig.go().importing(&["switch"]);
    go.run();

    assert!(go.seen.borrow().is_empty(), "{:?}", go.seen.borrow());
    assert_eq!(rig.names("Downloads/switch"), ["Game.ok", "Game.ok.part"]);
}
