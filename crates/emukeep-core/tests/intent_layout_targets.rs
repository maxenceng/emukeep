//! A layout needs an emulator in the intent that renders its system: what is refused at load when none
//! is, with the real adapters deciding which emulator renders which system.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{
    AdapterKind, Intent, NativeKey, Problem, SemanticEntry, TargetCatalog, load,
};
use emukeep_core::layout::SYSTEMS;

/// Loads an intent dir holding `shared` as `emukeep.toml` and an empty `emulators/<name>.toml`
/// for each of `emulators`.
fn load_with(shared: &str, emulators: &[&str]) -> Result<Intent, Vec<Problem>> {
    let files: Vec<(&str, &str)> = emulators.iter().map(|name| (*name, "")).collect();
    load_files(shared, &files)
}

/// Loads an intent dir holding `shared` as `emukeep.toml` and each of `emulators` as
/// `emulators/<name>.toml` with its text.
fn load_files(shared: &str, emulators: &[(&str, &str)]) -> Result<Intent, Vec<Problem>> {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("emukeep.toml"), shared).expect("write emukeep.toml");
    std::fs::create_dir(dir.path().join("emulators")).expect("create emulators/");
    for (name, text) in emulators {
        let file = dir.path().join("emulators").join(format!("{name}.toml"));
        std::fs::write(file, text).expect("write an emulator file");
    }
    load(
        dir.path(),
        &AdapterRegistry::new(Path::new("/path/to/home")),
    )
}

fn problems(shared: &str, emulators: &[&str]) -> Vec<String> {
    match load_with(shared, emulators) {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn a_layout_no_declared_emulator_renders_is_refused_at_its_name() {
    let found = problems("\n\n[layout.ps2]\ncross = \"south\"\n", &[]);

    assert_eq!(
        found,
        vec![
            "emukeep.toml:3: no emulator in the intent renders layout `ps2`: add a file under \
             emulators/ for pcsx2"
                .to_owned()
        ]
    );
}

#[test]
fn the_same_layout_loads_once_its_emulator_has_a_file_even_an_empty_one() {
    let intent = load_with("[layout.ps2]\ncross = \"south\"\n", &["pcsx2"])
        .expect("the layout loads with pcsx2 declared");

    assert_eq!(intent.layouts().len(), 1);
}

#[test]
fn a_system_several_emulators_render_loads_with_any_one_of_them() {
    for emulator in ["eden", "ryubing"] {
        load_with("[layout.switch]\na = \"east\"\n", &[emulator])
            .unwrap_or_else(|found| panic!("switch with {emulator}: {found:?}"));
    }
    load_with(
        "[layout.gamecube]\na = \"south\"\n[layout.wii]\na = \"south\"\n",
        &["dolphin"],
    )
    .unwrap_or_else(|found| panic!("gamecube and wii with dolphin: {found:?}"));
}

#[test]
fn a_switch_layout_with_neither_emulator_names_both() {
    let found = problems("[layout.switch]\na = \"east\"\n", &["pcsx2"]);

    assert_eq!(
        found,
        vec![
            "emukeep.toml:1: no emulator in the intent renders layout `switch`: add a file under \
             emulators/ for eden or ryubing"
                .to_owned()
        ]
    );
}

#[test]
fn a_retropad_layout_with_no_retroarch_is_refused() {
    let found = problems("[layout.retropad]\na = \"east\"\n", &["dolphin"]);

    assert_eq!(
        found,
        vec![
            "emukeep.toml:1: no emulator in the intent renders layout `retropad`: add a file under \
             emulators/ for retroarch"
                .to_owned()
        ]
    );
}

#[test]
fn a_layout_with_overrides_and_no_emulator_is_one_problem_at_its_name() {
    let found = problems(
        "[layout.gamecube]\na = \"south\"\n\
         [layout.gamecube.family.steam]\nz = \"paddle1\"\n\
         [layout.gamecube.game.GALE01]\nz = \"l1\"\n",
        &[],
    );

    assert_eq!(
        found,
        vec![
            "emukeep.toml:1: no emulator in the intent renders layout `gamecube`: add a file under \
             emulators/ for dolphin"
                .to_owned()
        ]
    );
}

#[test]
fn a_generic_target_renders_no_layout() {
    let found = match load_files(
        "[layout.ps2]\ncross = \"south\"\n",
        &[(
            "rpcs3",
            "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n",
        )],
    ) {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect::<Vec<_>>(),
    };

    assert_eq!(
        found,
        vec![
            "emukeep.toml:1: no emulator in the intent renders layout `ps2`: add a file under \
             emulators/ for pcsx2"
                .to_owned()
        ]
    );
}

#[test]
fn an_unknown_system_is_still_refused_by_its_name_alone() {
    let found = problems("[layout.dreamcast]\na = \"south\"\n", &[]);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("emukeep.toml:1: `dreamcast` is not a system with a layout"),
        "{found:?}"
    );
}

#[test]
fn every_system_with_a_layout_has_an_emulator_that_renders_it() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    for system in SYSTEMS {
        let renderers = registry
            .layout_renderers(system.name)
            .expect("the registry says which emulators render a layout");
        assert!(
            !renderers.is_empty(),
            "no emulator renders `{}`, so its layout could never load",
            system.name
        );
    }
}

/// A catalog that knows no emulator renders any layout: the four lists of which adapter renders
/// which system drifting apart.
struct NoRenderers;

impl TargetCatalog for NoRenderers {
    fn kind(&self, _: &str) -> Option<AdapterKind> {
        None
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }

    fn layout_renderers(&self, _: &str) -> Option<Vec<String>> {
        Some(Vec::new())
    }
}

#[test]
fn a_system_no_emulator_renders_is_refused_without_an_empty_list_of_emulators() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(
        dir.path().join("emukeep.toml"),
        "[layout.ps2]\ncross = \"south\"\n",
    )
    .expect("write emukeep.toml");

    let found: Vec<String> = match load(dir.path(), &NoRenderers) {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    };

    assert_eq!(
        found,
        vec!["emukeep.toml:1: no emulator emukeep knows renders layout `ps2`".to_owned()]
    );
}

#[test]
fn an_emulator_file_refused_for_its_own_reason_is_not_also_reported_missing() {
    let found = match load_files(
        "[layout.ps2]\ncross = \"south\"\n",
        &[(
            "pcsx2",
            "[paths]\n\"PCSX2.ini\" = { path = \"~/PCSX2.ini\", format = \"ini\" }\n",
        )],
    ) {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect::<Vec<_>>(),
    };

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("[paths] is only for targets"),
        "{found:?}"
    );
}

#[test]
fn a_native_entry_on_a_pads_type_is_refused_beside_the_layout_that_writes_it() {
    for (emulator, file, system) in [
        ("pcsx2", "PCSX2.ini", "ps2"),
        ("duckstation", "settings.ini", "ps1"),
    ] {
        let found = match load_files(
            &format!("[layout.{system}]\n"),
            &[(emulator, &format!("[\"{file}\".Pad2]\nType = \"None\"\n"))],
        ) {
            Ok(_) => panic!("expected the intent to be refused"),
            Err(problems) => problems.iter().map(ToString::to_string).collect::<Vec<_>>(),
        };

        assert!(
            found[0].contains(&format!("written by layout `{system}`")),
            "{found:?}"
        );
    }
}
