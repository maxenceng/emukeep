//! A machine that cannot take PS4 items yet leaves them in the watch folder, whole, and says why:
//! no item is at fault, so none fails. The next run imports them once the machine changes.

mod support;

use emukeep_core::import::pass::{Importer, Importers, text};
use support::pass::Rig;
use support::ps3::Running;
use support::ps4::{Ps4Home, settled};

const ID: &str = "CUSA03173";

fn held(home: &Ps4Home) -> Option<String> {
    home.importer(home.options()).held()
}

#[test]
fn a_machine_that_is_ready_holds_nothing() {
    assert_eq!(held(&Ps4Home::new()), None);
}

#[test]
fn a_ps4_system_with_no_game_serial_command_holds_the_items_and_names_the_custom_system_file() {
    let home = Ps4Home::new();
    home.write(
        "ES-DE/custom_systems/es_systems.xml",
        "<systemList><system><name>ps4</name><fullname>PS4</fullname><path>%ROMPATH%/ps4</path><extension>.ps4</extension><command label=\"Mine\">/bin/true %ROM%</command><platform>ps4</platform><theme>ps4</theme></system></systemList>",
    );

    let why = held(&home).expect("held");

    assert!(why.contains("shadPS4 Game Serial (Standalone)"), "{why}");
    assert!(why.contains("custom_systems/es_systems.xml"), "{why}");
}

#[test]
fn a_custom_ps4_system_that_has_the_command_holds_nothing() {
    let home = Ps4Home::new();
    home.write(
        "ES-DE/custom_systems/es_systems.xml",
        "<systemList><system><name>ps4</name><fullname>PS4</fullname><path>%ROMPATH%/ps4</path><extension>.ps4</extension><command label=\"shadPS4 Game Serial (Standalone)\">/bin/true %INJECT%=%BASENAME%.ps4</command><platform>ps4</platform><theme>ps4</theme></system></systemList>",
    );

    assert_eq!(held(&home), None);
}

#[test]
fn no_es_de_holds_the_items() {
    let home = Ps4Home::new();
    std::fs::remove_dir_all(home.path("ES-DE")).expect("remove");

    let why = held(&home).expect("held");

    assert!(why.contains("ES-DE was not found"), "{why}");
}

#[test]
fn no_shadps4_holds_the_items() {
    let home = Ps4Home::new();
    home.without_shadps4();

    let why = held(&home).expect("held");

    assert!(why.contains("shadPS4 was not found"), "{why}");
}

#[test]
fn a_config_with_no_enabled_install_dir_holds_the_items() {
    let home = Ps4Home::new();
    home.shadps4_config(&[("games", false)], Some("dlc"));

    let why = held(&home).expect("held");

    assert!(why.contains("no enabled install dir"), "{why}");
}

#[test]
fn a_config_with_no_addon_dir_holds_the_items() {
    let home = Ps4Home::new();
    home.shadps4_config(&[("games", true)], None);

    let why = held(&home).expect("held");

    assert!(why.contains("no addon dir"), "{why}");
}

#[test]
fn a_config_that_cannot_be_read_holds_the_items_and_says_so() {
    let home = Ps4Home::new();
    home.write(".local/share/shadPS4/config.json", "{ broken");

    let why = held(&home).expect("held");

    assert!(why.contains("settings cannot be read"), "{why}");
}

#[test]
fn an_es_de_with_no_ps4_folder_holds_the_items() {
    let home = Ps4Home::new();
    std::fs::remove_dir(home.path("roms/ps4")).expect("remove");

    let why = held(&home).expect("held");

    assert!(why.contains("ps4 folder"), "{why}");
}

#[test]
fn the_items_wait_while_es_de_or_shadps4_runs_and_the_log_names_the_program() {
    let home = Ps4Home::new();
    let waits = |running: Vec<&'static str>| {
        home.importer_with(home.options(), Box::new(Running(running)))
            .held()
    };

    assert_eq!(waits(vec!["es-de"]).as_deref(), Some("ES-DE is running"));
    assert_eq!(
        waits(vec!["shadps4"]).as_deref(),
        Some("shadPS4 is running")
    );
    assert_eq!(waits(vec!["bash", "retroarch"]), None);
}

#[test]
fn held_items_stay_in_the_watch_folder_untouched_and_the_log_says_why_then_the_next_run_imports_them()
 {
    let rig = Rig::new();
    let home = Ps4Home::in_home(&rig.home());
    home.without_shadps4();
    let game = home.game_download("Bloodborne", ID, "Bloodborne", "01.00");
    let pkg = home.download("Game.pkg", &emukeep_testkit::ps4::pkg(100));
    settled(&game);
    settled(&pkg);
    let importers = |home: &Ps4Home| Importers::none().with("ps4", home.importer(home.options()));

    let report = rig.go().importers(importers(&home)).run();

    assert_eq!(rig.names("Downloads/ps4"), ["Bloodborne", "Game.pkg"]);
    assert!(rig.failed("ps4").is_empty());
    assert!(rig.trashed().is_empty());
    assert!(game.join("eboot.bin").exists());
    assert_eq!(report.held.len(), 1, "{report:?}");
    assert!(
        rig.log().contains("ps4: shadPS4 was not found"),
        "{}",
        rig.log()
    );
    assert!(text(&report).contains("waiting  ps4: shadPS4 was not found"));

    home.write("Applications/Shadps4-qt.AppImage", "");
    let report = rig.go().importers(importers(&home)).run();

    assert!(report.held.is_empty(), "{report:?}");
    assert!(
        home.path("games/CUSA03173/eboot.bin").is_file(),
        "games: {:?}\nin CUSA03173: {:?}\nwatch folder: {:?}\nfailed: {:?}\n{report:?}\nlog:\n{}",
        home.names("games"),
        home.names("games/CUSA03173"),
        rig.names("Downloads/ps4"),
        rig.failed("ps4"),
        rig.log()
    );
}
