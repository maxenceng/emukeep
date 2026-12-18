//! `apply` on Cemu's fixture homes: a game's own profile, read as Cemu reads it, and started from
//! the profile Cemu ships for the title when the user has none.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run};
use support::doctor::{Fixture, snapshot};

const OWN: &str = "00050000101c9500";
const SHIPPED: &str = "0005000010101a00";
const OWN_FILE: &str = ".config/Cemu/gameProfiles/00050000101c9500.ini";
const NEW_FILE: &str = ".config/Cemu/gameProfiles/0005000010101a00.ini";

fn cemu(toml: &str) -> Fixture {
    machine("cemu-native", "cemu", toml)
}

#[test]
fn an_entry_is_applied_to_the_profile_as_cemu_reads_its_names_and_the_second_run_changes_nothing() {
    // The file spells the section `Graphics` and the key `accurateShaderMul`; the entry does not.
    let fixture = cemu(&format!(
        "[game.{OWN}.\"gameProfile.ini\".graphics]\nACCURATESHADERMUL = false\n"
    ));
    let before = fixture.home.read(OWN_FILE);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(OWN_FILE),
        before.replace("accurateShaderMul = true", "accurateShaderMul = false")
    );
    let again = run(&fixture, &registry(&fixture), &[], Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_value_cemu_reads_as_the_one_wanted_is_left_as_the_file_has_it() {
    let fixture = cemu(&format!(
        "[game.{OWN}.\"gameProfile.ini\".GRAPHICS]\naccurateshadermul = true\n"
    ));
    let before = fixture.home.read(OWN_FILE);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(fixture.home.read(OWN_FILE), before);
}

#[test]
fn a_game_with_no_profile_gets_the_one_cemu_ships_with_the_entries_on_top() {
    let fixture = cemu(&format!(
        "[game.{SHIPPED}.\"gameProfile.ini\".graphics]\ngraphics_api = 0\n\
         [game.{SHIPPED}.\"gameProfile.ini\".CPU]\ncpuMode = 4\n"
    ));

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(NEW_FILE),
        "[General]\nloadSharedLibraries = true\nstartWithPadView = true\n\n[Graphics]\ngraphics_api = 0\n\n[CPU]\ncpuMode = 4\n"
    );
}

#[test]
fn a_game_cemu_ships_no_profile_for_gets_a_file_holding_only_the_entries() {
    let fixture = cemu("[game.0005000010199999.\"gameProfile.ini\".CPU]\ncpuMode = 4\n");

    run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(
        fixture
            .home
            .read(".config/Cemu/gameProfiles/0005000010199999.ini"),
        "[CPU]\ncpuMode = 4\n"
    );
}

#[test]
fn entries_the_shipped_profile_already_holds_create_no_file() {
    let fixture = cemu(&format!(
        "[game.{SHIPPED}.\"gameProfile.ini\".General]\nstartWithPadView = true\n"
    ));

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(!fixture.home.path().join(NEW_FILE).exists());
}

#[test]
fn a_shipped_profile_that_exists_but_cannot_be_read_is_an_error_and_nothing_is_written() {
    let fixture = cemu(&format!(
        "[game.{SHIPPED}.\"gameProfile.ini\".CPU]\ncpuMode = 4\n"
    ));
    let shipped = fixture
        .home
        .path()
        .join(format!("usr/share/Cemu/gameProfiles/default/{SHIPPED}.ini"));
    fs::remove_file(&shipped).expect("remove");
    fs::create_dir(&shipped).expect("a folder cannot be read as a profile");
    let before = snapshot(fixture.home.path());

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_ne!(report.targets[0].status, Status::Written, "{report:?}");
    assert_ne!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains(&shipped.display().to_string()),
        "{report:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

fn appimage_source(
    fixture: &Fixture,
    runtime: support::appimage::StandIn,
) -> emukeep_core::adapters::AdapterRegistry {
    use emukeep_core::adapters::{AdapterRegistry, Host};
    AdapterRegistry::on(Host::at(fixture.home.path()))
        .with_appimage_runtime(std::sync::Arc::new(runtime))
}

#[test]
fn an_appimages_shipped_profile_is_read_from_inside_the_image() {
    let fixture = machine(
        "cemu-appimage",
        "cemu",
        &format!("[game.{SHIPPED}.\"gameProfile.ini\".CPU]\ncpuMode = 4\n"),
    );
    let runtime = support::appimage::StandIn::new()
        .member("usr/bin/Cemu", b"\0Cemu 2.6\0")
        .member(
            &format!("usr/share/Cemu/gameProfiles/default/{SHIPPED}.ini"),
            b"[General]\nstartWithPadView = true\n",
        );

    let report = support::apply::run_admitted(
        &fixture,
        &appimage_source(&fixture, runtime),
        Flags::default(),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(NEW_FILE),
        "[General]\nstartWithPadView = true\n[CPU]\ncpuMode = 4\n"
    );
}

#[test]
fn an_appimage_that_cannot_be_unpacked_for_its_shipped_profile_is_an_error_not_none() {
    let fixture = machine(
        "cemu-appimage",
        "cemu",
        &format!("[game.{SHIPPED}.\"gameProfile.ini\".CPU]\ncpuMode = 4\n"),
    );
    let before = snapshot(fixture.home.path());

    let report = support::apply::run_admitted(
        &fixture,
        &appimage_source(&fixture, support::appimage::StandIn::unrunnable()),
        Flags::default(),
    );

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}
