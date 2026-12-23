//! A full probe of the emulators that open a window (Cemu, Dolphin, PCSX2, DuckStation), on their
//! fixture homes with a fake build: it is started in the nested display, given the staged config
//! in a scratch, closed as its recipe says, and the user's files are byte-identical afterwards.

mod support;

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use emukeep_core::update::{Display, Verdict};
use support::probe::{Machine, variables};
use support::rig::{Rig, rig, scratch_file};

struct Case {
    fixture: &'static str,
    emulator: &'static str,
    toml: &'static str,
    binary: &'static str,
    tag: &'static str,
    /// The config the entry is staged in, under the user's home.
    config: &'static str,
    /// How the recipe closes the build.
    closes: &'static [&'static str],
}

/// Probes the case with a build that saves what it was given, and returns what it was given.
fn probe(case: &Case) -> (Rig, emukeep_core::update::Report, Rc<Machine>, String) {
    let rig = rig(case.fixture, case.emulator, case.toml, case.binary);
    let given = Rc::new(RefCell::new(String::new()));
    let seen = given.clone();
    let config = case.config;
    let machine = Machine::new(move |vars| {
        *seen.borrow_mut() = fs::read_to_string(scratch_file(vars, config)).expect("staged config");
    });
    let before = rig.files();

    let report = rig.probe(&machine, case.tag);

    assert_eq!(
        rig.files(),
        before,
        "{}: the real home is byte-identical",
        case.emulator
    );
    let given = given.borrow().clone();
    (rig, report, machine, given)
}

fn check(case: &Case) {
    let (rig, report, machine, given) = probe(case);

    assert_eq!(
        report.verdict,
        Verdict::Intact,
        "{}: {}",
        case.emulator,
        report.text()
    );
    assert_eq!(report.entries.len(), 1, "{}", case.emulator);
    let launches = machine.launches.borrow();
    assert_eq!(launches[0].display, Display::Nested, "{}", case.emulator);
    assert_eq!(*machine.closes.borrow(), case.closes, "{}", case.emulator);
    assert!(
        launches[0].program.ends_with(case.binary),
        "{}: {:?}",
        case.emulator,
        launches[0].program
    );
    let vars = variables(&launches[0]);
    assert!(vars["HOME"].starts_with(rig.scratch.path().to_str().expect("utf-8")));
    let real = fs::read_to_string(rig.home.path().join(case.config)).expect("real config");
    assert_ne!(
        given, real,
        "{}: the entry is staged in the copy only",
        case.emulator
    );
}

#[test]
fn cemu_is_closed_by_its_window_and_its_staged_config_is_the_copys_alone() {
    check(&Case {
        fixture: "cemu-native",
        emulator: "cemu",
        toml: "[\"settings.xml\".content]\nfullscreen = true\n",
        binary: "Cemu",
        tag: "9.0",
        config: ".config/Cemu/settings.xml",
        closes: &["close window"],
    });
}

#[test]
fn dolphin_is_closed_by_sigterm() {
    check(&Case {
        fixture: "dolphin-native",
        emulator: "dolphin",
        toml: "[\"GFX.ini\".Settings]\nShowFPS = true\n",
        binary: "dolphin-emu",
        tag: "2612",
        config: ".config/dolphin-emu/GFX.ini",
        closes: &["terminate"],
    });
}

#[test]
fn pcsx2_is_closed_by_sigterm_once_its_migration_write_is_seen() {
    check(&Case {
        fixture: "pcsx2-native",
        emulator: "pcsx2",
        toml: "[\"PCSX2.ini\".\"EmuCore/GS\"]\nVsyncEnable = false\n",
        binary: "pcsx2-qt",
        tag: "v9.0.0",
        config: ".config/PCSX2/inis/PCSX2.ini",
        closes: &["terminate"],
    });
}

#[test]
fn duckstation_is_closed_by_sigterm() {
    check(&Case {
        fixture: "duckstation-native",
        emulator: "duckstation",
        toml: "[\"settings.ini\".GPU]\nMultisamples = 4\n",
        binary: "duckstation-qt",
        tag: "0.1-99999",
        config: ".local/share/duckstation/settings.ini",
        closes: &["terminate"],
    });
}

#[test]
fn a_pcsx2_that_finds_nothing_to_migrate_is_closed_and_keeps_every_entry() {
    let rig = rig(
        "pcsx2-native",
        "pcsx2",
        "[\"PCSX2.ini\".\"EmuCore/GS\"]\nVsyncEnable = false\n",
        "pcsx2-qt",
    );
    let machine = Machine::silent();
    let before = rig.files();

    let report = rig.probe(&machine, "v9.0.0");

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert_eq!(*machine.closes.borrow(), ["terminate"]);
    assert_eq!(rig.files(), before);
}
