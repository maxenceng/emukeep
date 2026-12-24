//! `doctor` under `merge-discs`: ES-DE found, its ROM and media folders found and writable, and
//! each ES-DE system with its active emulator and whether that emulator reads `.m3u`.

mod support;

use std::fs;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use emukeep_testkit::{close_folder, reopen_folder};
use support::doctor::Fixture;

/// A home with ES-DE's folders: ROMs for psx, ps2 and 3do, media, and a game list for psx and ps2.
fn with_esde() -> Fixture {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");
    let home = fixture.home.path();
    let at = |relative: &str, text: &str| {
        let path = home.join(relative);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(path, text).expect("write");
    };
    at(
        "ES-DE/settings/es_settings.xml",
        &format!(
            "<?xml version=\"1.0\"?>\n<string name=\"MediaDirectory\" value=\"{0}/media\" />\n<string name=\"ROMDirectory\" value=\"{0}/roms\" />\n",
            home.display()
        ),
    );
    for system in ["psx", "ps2", "3do"] {
        fs::create_dir_all(home.join("roms").join(system)).expect("a system folder");
    }
    fs::create_dir_all(home.join("media")).expect("media");
    at(
        "ES-DE/gamelists/psx/gamelist.xml",
        "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>DuckStation (Standalone)</label>\n</alternativeEmulator>\n<gameList />\n",
    );
    at(
        "ES-DE/gamelists/ps2/gamelist.xml",
        "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>PCSX2 (Standalone)</label>\n</alternativeEmulator>\n<gameList />\n",
    );
    fixture
}

fn checks(report: &Report) -> &[Check] {
    match report.usage(Feature::MergeDiscs) {
        Usage::Used(checks) => checks,
        other => panic!("merge-discs is {other:?}"),
    }
}

fn named<'a>(report: &'a Report, name: &str) -> &'a Check {
    checks(report)
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", checks(report)))
}

#[test]
fn es_de_its_folders_and_each_system_with_its_emulator_are_reported() {
    let report = with_esde().examine();

    assert_eq!(named(&report, "ES-DE").status, Status::Ready);
    assert_eq!(named(&report, "ES-DE ROM folder").status, Status::Ready);
    assert_eq!(named(&report, "ES-DE media folder").status, Status::Ready);
    let psx = named(&report, "merge-discs: psx");
    assert_eq!(psx.status, Status::Ready);
    assert!(
        psx.detail
            .contains("merges its sets: DuckStation (Standalone) reads .m3u"),
        "{psx:?}"
    );
    let ps2 = named(&report, "merge-discs: ps2");
    assert!(
        ps2.detail
            .contains("PCSX2 (Standalone) does not read .m3u playlists"),
        "{ps2:?}"
    );
    let three_do = named(&report, "merge-discs: 3do");
    assert!(three_do.detail.contains("has no .m3u"), "{three_do:?}");
    assert!(
        !checks(&report)
            .iter()
            .any(|c| c.name == "merge-discs: snes"),
        "a system with no ROM folder is not listed"
    );
    assert!(report.is_ready());
}

#[test]
fn a_machine_without_es_de_does_not_use_the_feature_unless_the_intent_lists_sets() {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");
    assert!(matches!(
        fixture.examine().usage(Feature::MergeDiscs),
        Usage::NotUsed
    ));

    fixture.intent_file(
        "emukeep.toml",
        "[multidisc.groups.psx]\n\"A\" = [\"a1.chd\", \"a2.chd\"]\n",
    );
    let report = fixture.examine();
    assert_eq!(named(&report, "ES-DE").status, Status::Missing);
    assert!(matches!(
        report.gate(Feature::MergeDiscs, Targets::All),
        Gate::Stop { .. }
    ));
}

#[test]
fn a_missing_rom_folder_stops_the_command_and_a_missing_media_folder_only_warns() {
    let fixture = with_esde();
    fs::remove_dir_all(fixture.home.path().join("media")).unwrap();
    let report = fixture.examine();
    assert_eq!(named(&report, "ES-DE media folder").status, Status::Warning);
    assert!(matches!(
        report.gate(Feature::MergeDiscs, Targets::All),
        Gate::Go { .. }
    ));

    fs::remove_dir_all(fixture.home.path().join("roms")).unwrap();
    let report = fixture.examine();
    assert_eq!(named(&report, "ES-DE ROM folder").status, Status::Missing);
    assert!(matches!(
        report.gate(Feature::MergeDiscs, Targets::All),
        Gate::Stop { .. }
    ));
}

#[test]
fn a_folder_that_cannot_be_written_is_missing() {
    let fixture = with_esde();
    let media = fixture.home.path().join("media");
    close_folder(&media);

    let report = fixture.examine();
    reopen_folder(&media);

    let check = named(&report, "ES-DE media folder");
    assert_eq!(check.status, Status::Missing);
    assert!(check.detail.contains("not writable"), "{check:?}");
}
