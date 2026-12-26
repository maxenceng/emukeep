//! `prune` skips the targets that have no per-game files, and says so: a generic file target, RPCS3
//! and shadPS4 (whose per-game entries are patches, which hold no setting to prune), and the EmuDeck
//! and ES-DE frontends.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::Status;
use support::apply::{RPCS3, machine};
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;
use support::prune::{Kept, run};

fn skipped(fixture: &Fixture, name: &str) {
    let registry = AdapterRegistry::new(fixture.home.path());
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    let report = run(fixture, &registry, &[name], true, &backups);

    let target = &report.targets[0];
    assert_eq!(target.status, Status::Skipped, "{report:?}");
    assert_eq!(
        target.reason.as_deref(),
        Some(format!("{name} has no per-game files").as_str())
    );
    assert!(report.succeeded());
}

#[test]
fn a_generic_target_is_skipped() {
    let ppsspp = "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini\", format = \"ini\" }\n";
    skipped(&machine("ppsspp", "ppsspp", ppsspp), "ppsspp");
}

#[test]
fn rpcs3_and_shadps4_are_skipped_though_they_have_per_game_entries() {
    skipped(&machine("rpcs3", "rpcs3", RPCS3), "rpcs3");
    let shadps4 = machine("shadps4", "shadps4", "[game.CUSA00207]\nenable = [\"x\"]\n");
    let image = shadps4.home.path().join("Applications/Shadps4-qt.AppImage");
    std::fs::create_dir_all(image.parent().expect("a parent")).expect("dirs");
    std::fs::write(image, "").expect("write the AppImage stand-in");
    skipped(&shadps4, "shadps4");
}

#[test]
fn the_emudeck_frontend_is_skipped() {
    let fixture = Fixture {
        home: Home::from_fixture("emudeck"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file(
        "emukeep.toml",
        "[frontend.emudeck.\"settings.json\".automap]\ndolphin = true\n",
    );
    skipped(&fixture, "emudeck");
}

#[test]
fn the_esde_frontend_is_skipped() {
    let fixture = Fixture {
        home: Home::from_fixture("esde"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file(
        "emukeep.toml",
        "[frontend.esde]\nplace = [\"es_systems.xml\"]\n",
    );
    fixture.intent_file("files/es_systems.xml", "<systemList/>\n");
    skipped(&fixture, "esde");
}
