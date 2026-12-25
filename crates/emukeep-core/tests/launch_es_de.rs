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

/// The `<system>` of `name` in the example, as text.
fn system(name: &str) -> String {
    let systems = example("files/es_systems.xml");
    let from = systems
        .find(&format!("<name>{name}</name>"))
        .expect("the system is there");
    let start = systems[..from].rfind("<system>").expect("its start");
    let end = from + systems[from..].find("</system>").expect("its end");
    systems[start..end].to_owned()
}

#[test]
fn the_wiiu_system_lists_wiiu_files_and_not_tmd_and_starts_one_by_the_title_id_it_holds() {
    let wiiu = system("wiiu");

    let extensions = wiiu
        .split("<extension>")
        .nth(1)
        .and_then(|rest| rest.split("</extension>").next())
        .expect("its extensions")
        .to_lowercase();
    let listed: Vec<&str> = extensions.split_whitespace().collect();
    assert!(listed.contains(&".wiiu"), "{extensions}");
    assert!(
        !listed.contains(&".tmd"),
        "a NUS dump in ES-DE's folder would be listed once for each of its files: {extensions}"
    );
    for image in [".wua", ".wud", ".wux", ".wuhb"] {
        assert!(listed.contains(&image), "{image}");
    }
    assert!(
        wiiu.contains("%EMULATOR_EMUKEEP% launch cemu -- -f -t %INJECT%=%BASENAME%.wiiu</command>"),
        "{wiiu}"
    );
    assert!(
        wiiu.contains("%EMULATOR_EMUKEEP% launch cemu -- -f -g %ROM%</command>"),
        "an image is started by its path: {wiiu}"
    );
}
