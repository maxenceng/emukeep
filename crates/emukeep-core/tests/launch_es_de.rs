//! The worked ES-DE pair shipped in the docs: `apply` places it as content files, it is well
//! formed, and it points every v1 emulator at `emukeep launch`.

mod support;

use std::fs;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::adapters::codec::{self, Format};
use emukeep_core::apply::Status;
use support::apply::{Flags, run};
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/examples/es-de");

fn example(relative: &str) -> String {
    fs::read_to_string(format!("{EXAMPLE}/{relative}")).expect("read the shipped example")
}

#[test]
fn the_example_intent_places_both_files_into_custom_systems() {
    let fixture = Fixture {
        home: Home::from_fixture("esde"),
        processes: Box::new(FakeProcesses::default()),
    };
    for file in [
        "emukeep.toml",
        "files/es_systems.xml",
        "files/es_find_rules.xml",
    ] {
        fixture.intent_file(file, &example(file));
    }

    let report = run(
        &fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        Flags::default(),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    for name in ["es_systems.xml", "es_find_rules.xml"] {
        assert_eq!(
            fs::read_to_string(fixture.home.path().join("ES-DE/custom_systems").join(name))
                .expect("placed"),
            example(&format!("files/{name}"))
        );
    }
}

#[test]
fn both_files_are_well_formed_xml() {
    for name in ["es_systems.xml", "es_find_rules.xml"] {
        let text = example(&format!("files/{name}"));

        assert!(codec::open(Format::Xml, name, &text).is_ok(), "{name}");
    }
}

#[test]
fn every_v1_emulator_is_started_through_emukeep_launch() {
    let systems = example("files/es_systems.xml");

    for emulator in [
        "cemu",
        "eden",
        "dolphin",
        "retroarch",
        "azahar",
        "pcsx2",
        "duckstation",
        "ryubing",
        "rpcs3",
        "ppsspp",
        "shadps4",
        "primehack",
    ] {
        assert!(
            systems.contains(&format!("%EMULATOR_EMUKEEP% launch {emulator} -- ")),
            "{emulator}"
        );
    }
}

#[test]
fn no_command_goes_through_emudecks_launchers_and_every_one_goes_through_emukeep() {
    let systems = example("files/es_systems.xml");

    let commands: Vec<&str> = systems
        .lines()
        .filter(|line| line.contains("<command"))
        .collect();

    assert!(!commands.is_empty());
    for command in commands {
        assert!(command.contains("%EMULATOR_EMUKEEP% launch "), "{command}");
        assert!(!command.to_lowercase().contains("emudeck"), "{command}");
        assert!(!command.contains(".sh"), "{command}");
    }
    assert!(example("files/es_find_rules.xml").contains("<emulator name=\"EMUKEEP\">"));
}
