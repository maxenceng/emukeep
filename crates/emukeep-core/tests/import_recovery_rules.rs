mod support;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use emukeep_core::adapters::ProcessList;
use emukeep_core::import::pass::{Importers, Report, text};
use emukeep_testkit::ps4::{UPDATE, param_sfo};
use support::pass::Rig;
use support::ps3::Running;
use support::ps4::Ps4Home;

const ID: &str = "CUSA03173";
const STAGED: &str = "games/.CUSA03173-UPDATE.emukeep-new";
const SET_ASIDE: &str = "games/CUSA03173-UPDATE (replaced 01.09)";
const INSTALLED: &str = "games/CUSA03173-UPDATE";

fn home_in(rig: &Rig) -> Ps4Home {
    let home = Ps4Home::in_home(&rig.home());
    home.installed_game(ID, "01.00");
    home
}

fn update_at(home: &Ps4Home, folder: &str, version: Option<&str>) {
    home.write_bytes(
        &format!("{folder}/sce_sys/param.sfo"),
        &param_sfo(ID, UPDATE, "Bloodborne", None, version),
    );
    home.write(
        &format!("{folder}/eboot.bin"),
        version.unwrap_or("unreadable"),
    );
}

fn eboot(home: &Ps4Home, folder: &str) -> String {
    home.read(&format!("{folder}/eboot.bin"))
}

fn run(rig: &Rig, home: &Ps4Home) -> Report {
    rig.go()
        .importers(Importers::none().with("ps4", home.importer(home.options())))
        .run()
}

#[test]
fn a_staged_update_no_newer_than_the_installed_one_goes_to_the_trash() {
    for staged in ["01.11", "01.09"] {
        let rig = Rig::new();
        let home = home_in(&rig);
        update_at(&home, INSTALLED, Some("01.11"));
        update_at(&home, STAGED, Some(staged));

        let report = run(&rig, &home);

        assert_eq!(eboot(&home, INSTALLED), "01.11", "{report:?}");
        assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
        assert_eq!(rig.trashed(), [".CUSA03173-UPDATE.emukeep-new"]);
    }
}

#[test]
fn a_version_that_cannot_be_read_on_either_side_changes_neither_and_names_the_staged_folder() {
    for (installed, staged) in [(None, Some("01.11")), (Some("01.09"), None)] {
        let rig = Rig::new();
        let home = home_in(&rig);
        update_at(&home, INSTALLED, installed);
        update_at(&home, STAGED, staged);

        let report = run(&rig, &home);

        assert_eq!(
            home.names("games"),
            [
                ".CUSA03173-UPDATE.emukeep-new",
                "CUSA03173",
                "CUSA03173-UPDATE"
            ]
        );
        assert!(rig.trashed().is_empty(), "{report:?}");
        assert!(
            rig.log().contains(".CUSA03173-UPDATE.emukeep-new"),
            "{}",
            rig.log()
        );
    }
}

#[test]
fn an_unreadable_staged_update_beside_a_set_aside_one_gets_the_old_one_put_back() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, SET_ASIDE, Some("01.09"));
    update_at(&home, STAGED, None);

    let report = run(&rig, &home);

    assert_eq!(eboot(&home, INSTALLED), "01.09", "{report:?}");
    assert_eq!(
        home.names("games"),
        [
            ".CUSA03173-UPDATE.emukeep-new",
            "CUSA03173",
            "CUSA03173-UPDATE"
        ]
    );
    assert!(
        rig.log().contains(".CUSA03173-UPDATE.emukeep-new"),
        "{}",
        rig.log()
    );
}

#[test]
fn a_set_aside_update_with_nothing_staged_or_installed_is_put_back() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, SET_ASIDE, Some("01.09"));

    let report = run(&rig, &home);

    assert_eq!(eboot(&home, INSTALLED), "01.09", "{report:?}");
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
    assert!(rig.log().contains("was put back"), "{}", rig.log());
}

#[test]
fn of_several_staged_updates_the_newest_is_put_in_place_and_the_others_are_trashed() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, STAGED, Some("01.10"));
    update_at(
        &home,
        "games/.CUSA03173-UPDATE (2).emukeep-new",
        Some("01.12"),
    );

    let report = run(&rig, &home);

    assert_eq!(eboot(&home, INSTALLED), "01.12", "{report:?}");
    assert_eq!(home.names("games"), ["CUSA03173", "CUSA03173-UPDATE"]);
    assert_eq!(rig.trashed(), [".CUSA03173-UPDATE.emukeep-new"]);
}

#[test]
fn an_update_imported_beside_a_staged_one_leaves_the_staged_one_where_it_is() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, INSTALLED, Some("01.09"));
    update_at(&home, STAGED, Some("01.11"));
    let next = home.update_download("Patch", ID, "Bloodborne", "01.10");

    let found = home.import(home.options(), &next, "Patch");

    assert_eq!(eboot(&home, STAGED), "01.11", "{found:?}");
    assert_eq!(eboot(&home, INSTALLED), "eboot", "{found:?}");
}

#[test]
fn paths_named_on_the_command_line_finish_an_interrupted_swap_first() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, INSTALLED, Some("01.09"));
    update_at(&home, STAGED, Some("01.11"));
    let next = home.update_download("Patch", ID, "Bloodborne", "01.10");

    let report = rig
        .go()
        .importers(Importers::none().with("ps4", home.importer(home.options())))
        .paths(&[&next], Some("ps4"))
        .run();

    assert_eq!(eboot(&home, INSTALLED), "01.11", "{report:?}");
    assert_eq!(report.skipped.len(), 1, "{report:?}");
}

struct UntilClosed(Rc<Cell<bool>>);

impl ProcessList for UntilClosed {
    fn process_names(&self) -> std::io::Result<Vec<String>> {
        let running = if self.0.get() {
            Vec::new()
        } else {
            vec!["es-de"]
        };
        Running(running).process_names()
    }

    fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn executables(&self) -> std::io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
}

#[test]
fn while_es_de_runs_an_interrupted_swap_waits_and_the_log_says_so() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, INSTALLED, Some("01.09"));
    update_at(&home, STAGED, Some("01.11"));
    let importer = home.importer_with(home.options(), Box::new(UntilClosed(Rc::default())));

    let report = rig
        .go()
        .importers(Importers::none().with("ps4", importer))
        .run();

    assert_eq!(eboot(&home, INSTALLED), "01.09", "{report:?}");
    assert_eq!(eboot(&home, STAGED), "01.11", "{report:?}");
    assert!(
        matches!(report.held.as_slice(), [line] if line.contains("ES-DE is running")),
        "{report:?}"
    );
    assert!(text(&report).starts_with("waiting  ps4"), "{report:?}");
}

#[test]
fn a_swap_held_at_first_is_finished_at_a_later_pass_of_the_same_run() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, INSTALLED, Some("01.09"));
    update_at(&home, STAGED, Some("01.11"));
    rig.put_aged("ps4", "Late", "", Duration::ZERO);
    let closed = Rc::new(Cell::new(false));
    let importer = home.importer_with(home.options(), Box::new(UntilClosed(Rc::clone(&closed))));
    let go = rig.go().importers(Importers::none().with("ps4", importer));
    let clock = Rc::clone(&go.clock);
    clock.on_sleep(move |_| closed.set(true));

    let report = go.run();

    assert_eq!(eboot(&home, INSTALLED), "01.11", "{report:?}");
}

#[test]
fn a_system_with_no_interrupted_swap_adds_no_line_while_it_is_held() {
    let rig = Rig::new();
    let home = home_in(&rig);
    update_at(&home, INSTALLED, Some("01.09"));
    let importer = home.importer_with(home.options(), Box::new(UntilClosed(Rc::default())));

    let report = rig
        .go()
        .importers(Importers::none().with("ps4", importer))
        .run();

    assert!(!text(&report).contains("waiting"), "{report:?}");
    assert!(
        report.held.is_empty() && report.warnings.is_empty(),
        "{report:?}"
    );
    assert_eq!(rig.log(), "");
}
