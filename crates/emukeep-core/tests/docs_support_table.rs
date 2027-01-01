mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::intent::{AdapterKind, IMPORT_SYSTEMS, Target, TargetCatalog as _, TargetKind};
use emukeep_core::layout::SYSTEMS;
use emukeep_core::update::unknown_channel;
use support::homes::Home;

const README: &str = include_str!("../../../README.md");

const EMULATORS: [(&str, &str); 12] = [
    ("Cemu", "cemu"),
    ("Eden", "eden"),
    ("Dolphin", "dolphin"),
    ("RetroArch", "retroarch"),
    ("Azahar", "azahar"),
    ("PCSX2", "pcsx2"),
    ("DuckStation", "duckstation"),
    ("Ryubing", "ryubing"),
    ("RPCS3", "rpcs3"),
    ("shadPS4", "shadps4"),
    ("PPSSPP", "ppsspp"),
    ("PrimeHack", "primehack"),
];

const FRONTENDS: [(&str, &str); 2] = [("EmuDeck", "emudeck"), ("ES-DE", "esde")];

fn registry() -> AdapterRegistry {
    AdapterRegistry::new(Path::new("/path/to/home"))
}

fn table(first: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let cells = |line: &str| -> Vec<String> {
        line.trim_matches('|')
            .split('|')
            .map(|cell| cell.trim().replace('`', ""))
            .collect()
    };
    let mut lines = README
        .lines()
        .skip_while(|line| !line.starts_with(&format!("| {first} |")));
    let headings = cells(lines.next().unwrap_or_else(|| panic!("no `{first}` table")));
    lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let row = cells(line);
            assert_eq!(row.len(), headings.len(), "{line}");
            let row: BTreeMap<_, _> = headings.iter().cloned().zip(row).collect();
            (row[first].clone(), row)
        })
        .collect()
}

fn yes(does: bool) -> String {
    if does { "yes" } else { "no" }.to_owned()
}

fn reported(name: &str) -> BTreeMap<&'static str, String> {
    let home = match name {
        "rpcs3" | "shadps4" | "ppsspp" | "primehack" => Home::from_fixture(name),
        _ => Home::from_fixture(&format!("{name}-native")),
    };
    if matches!(name, "rpcs3" | "shadps4") {
        let applications = home.path().join("Applications");
        fs::create_dir_all(&applications).expect("create Applications");
        fs::write(applications.join(format!("{name}.AppImage")), "").expect("write an AppImage");
    }
    let registry = AdapterRegistry::on(Host {
        path: vec![home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(home.path())
    });
    let kind = registry
        .kind(name)
        .map_or(TargetKind::Generic, TargetKind::from);
    let adapter = registry
        .adapter(name, &Target::bare(kind))
        .expect("an adapter");
    let installs = adapter.installs();
    assert!(
        registry.kind(name).is_none() || !installs.is_empty(),
        "no install of {name} in its fixture home"
    );
    let systems: Vec<&str> = SYSTEMS
        .iter()
        .map(|system| system.name)
        .filter(|system| {
            registry
                .layout_renderers(system)
                .expect("a known system")
                .iter()
                .any(|target| target == name)
        })
        .collect();
    let released = unknown_channel(name, "no such channel").is_some();
    BTreeMap::from([
        (
            "Layouts",
            if systems.is_empty() {
                "no".to_owned()
            } else {
                systems.join(", ")
            },
        ),
        (
            "pads",
            yes(installs
                .iter()
                .any(|install| adapter.bindings(install).is_ok())),
        ),
        (
            "check-update, update",
            match (
                adapter.can_probe() && registry.kind(name).is_some(),
                released,
            ) {
                (false, _) => "no",
                (true, true) => "yes",
                (true, false) => "Flathub",
            }
            .to_owned(),
        ),
        (
            "prune",
            yes(installs
                .iter()
                .any(|install| matches!(adapter.per_game_files(install), Ok(Some(_))))),
        ),
    ])
}

#[test]
fn every_emulator_has_a_row_and_nothing_else_does() {
    let rows: BTreeSet<String> = table("Emulator").into_keys().collect();
    let expected: BTreeSet<String> = EMULATORS.map(|(shown, _)| shown.to_owned()).into();
    assert_eq!(rows, expected);
    for (shown, name) in EMULATORS {
        assert_ne!(
            registry().kind(name),
            Some(AdapterKind::Frontend),
            "{shown}"
        );
    }
}

#[test]
fn each_command_cell_says_what_the_adapter_reports() {
    let rows = table("Emulator");
    let mut wrong = Vec::new();
    for (shown, name) in EMULATORS {
        for (column, expected) in reported(name) {
            let cell = &rows[shown][column];
            if *cell != expected {
                wrong.push(format!(
                    "{shown}, {column}: the README says `{cell}`, the adapter `{expected}`"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_system_import_handles_is_some_emulators() {
    let mut handled: Vec<String> = table("Emulator")
        .into_values()
        .map(|row| row["import"].clone())
        .filter(|cell| cell != "no")
        .collect();
    handled.sort();
    let mut systems = IMPORT_SYSTEMS.map(str::to_owned);
    systems.sort();
    assert_eq!(handled, systems);
}

#[test]
fn every_emulator_says_what_it_was_run_on_and_what_its_settings_were_read_for() {
    for (shown, row) in table("Emulator") {
        for column in ["Run on", "Settings read for"] {
            assert!(!row[column].is_empty(), "{shown} has no `{column}`");
        }
    }
    let rows = table("Emulator");
    for (shown, name) in EMULATORS {
        let registry = registry();
        let kind = registry
            .kind(name)
            .map_or(TargetKind::Generic, TargetKind::from);
        let adapter = registry
            .adapter(name, &Target::bare(kind))
            .expect("an adapter");
        assert_eq!(
            rows[shown]["Settings read for"] == "no settings table",
            adapter.shipped_table().is_none(),
            "{shown}"
        );
    }
}

#[test]
fn each_frontend_says_whether_it_takes_native_entries() {
    let rows = table("Frontend");
    assert_eq!(rows.len(), FRONTENDS.len());
    for (shown, name) in FRONTENDS {
        assert_eq!(registry().kind(name), Some(AdapterKind::Frontend));
        assert_eq!(
            rows[shown]["Settings"],
            yes(registry().takes_native_entries(name)),
            "{shown}"
        );
    }
}
