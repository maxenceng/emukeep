//! How each adapter says `apply` starts a target that has no config yet, and that `check-update`'s
//! probe recipes are left as they were.

mod support;

use emukeep_core::adapters::{
    Adapter, AdapterRegistry, CloseMethod, Host, ProbeRecipe, StartCommand, StartMode, WriteMoment,
};
use emukeep_core::intent::{Target, TargetKind, Value};
use support::homes::Home;

/// Each emulator with its fixture home and the logical file it keeps its settings in.
const EMULATORS: [(&str, &str, &str); 8] = [
    ("cemu", "cemu-native", "settings.xml"),
    ("dolphin", "dolphin-native", "Dolphin.ini"),
    ("azahar", "azahar-native", "qt-config.ini"),
    ("eden", "eden-native", "qt-config.ini"),
    ("ryubing", "ryubing-native", "Config.json"),
    ("pcsx2", "pcsx2-native", "PCSX2.ini"),
    ("duckstation", "duckstation-native", "settings.ini"),
    ("retroarch", "retroarch-native", "retroarch.cfg"),
];

fn adapter(name: &str, home: &Home) -> Box<dyn Adapter> {
    AdapterRegistry::on(Host {
        path: vec![home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(home.path())
    })
    .adapter(name, &Target::bare(TargetKind::Emulator))
    .expect("an adapter")
}

fn recipes(name: &str, fixture: &str) -> (ProbeRecipe, ProbeRecipe) {
    let home = Home::from_fixture(fixture);
    let adapter = adapter(name, &home);
    let install = adapter.installs().remove(0);
    (
        adapter.first_run_recipe(&install).expect("a first run"),
        adapter.probe_recipe(&install).expect("a probe"),
    )
}

#[test]
fn every_emulator_names_the_file_that_holds_its_settings() {
    for (name, fixture, main) in EMULATORS {
        let home = Home::from_fixture(fixture);
        assert_eq!(adapter(name, &home).main_config(), Some(main), "{name}");
    }
}

#[test]
fn cemu_azahar_eden_dolphin_and_ryubing_first_run_as_they_are_probed() {
    for (name, fixture) in [
        ("cemu", "cemu-native"),
        ("azahar", "azahar-native"),
        ("eden", "eden-native"),
        ("dolphin", "dolphin-native"),
        ("ryubing", "ryubing-native"),
    ] {
        let (first, probe) = recipes(name, fixture);
        assert_eq!(first, probe, "{name}");
    }
}

#[test]
fn pcsx2_duckstation_and_retroarch_first_run_with_no_seeds_in_a_nested_display() {
    for (name, fixture, writes) in [
        ("pcsx2", "pcsx2-native", WriteMoment::AtStart),
        ("duckstation", "duckstation-native", WriteMoment::OnClose),
        ("retroarch", "retroarch-native", WriteMoment::OnClose),
    ] {
        let (first, probe) = recipes(name, fixture);
        assert_eq!(first.start, StartMode::NestedDisplay, "{name}");
        assert_eq!(first.close, CloseMethod::Sigterm, "{name}");
        assert_eq!(first.writes, writes, "{name}");
        assert!(first.seed.is_empty(), "{name}: {:?}", first.seed);
        assert!(!probe.seed.is_empty(), "{name}: the probe keeps its seeds");
    }
}

#[test]
fn the_probe_recipes_of_the_three_that_differ_are_unchanged() {
    let (_, pcsx2) = recipes("pcsx2", "pcsx2-native");
    assert_eq!(pcsx2.writes, WriteMoment::AtStartWhenMigrating);
    assert_eq!(pcsx2.seed.len(), 3);
    let (_, duckstation) = recipes("duckstation", "duckstation-native");
    assert_eq!(duckstation.seed.len(), 3);
    assert_eq!(duckstation.seed[0].0.key, "SetupWizardIncomplete");
    let (_, retroarch) = recipes("retroarch", "retroarch-native");
    assert_eq!(retroarch.start, StartMode::NoDisplay);
    assert_eq!(
        retroarch.seed[0].1,
        Value::String("null".into()),
        "video_driver"
    );
}

#[test]
fn each_seeded_emulator_opens_a_new_document_for_its_seeds() {
    for (name, fixture, main) in &EMULATORS[..4] {
        let home = Home::from_fixture(fixture);
        let adapter = adapter(name, &home);
        let install = adapter.installs().remove(0);
        std::fs::remove_file(&install.files[*main]).expect("never run");

        let mut open = adapter.new_config(&install, main).expect("a new document");
        for (key, value) in &adapter.first_run_recipe(&install).expect("a recipe").seed {
            open.codec.set(key, value).expect("the seed is set");
        }
        open.save().expect("saved");

        let saved = adapter.open(&install, main).expect("opens");
        for (key, value) in &adapter.first_run_recipe(&install).expect("a recipe").seed {
            assert_eq!(
                saved.codec.get(key).expect("read").as_ref(),
                Some(value),
                "{name} {}",
                key.key
            );
        }
    }
}

#[test]
fn a_new_cemu_config_is_an_xml_document_with_its_content_root() {
    let home = Home::from_fixture("cemu-native");
    let adapter = adapter("cemu", &home);
    let install = adapter.installs().remove(0);

    let open = adapter
        .new_config(&install, "settings.xml")
        .expect("a new document");

    assert_eq!(
        open.codec.render(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n</content>\n"
    );
}

#[test]
fn the_ryubing_flatpak_and_the_frontends_have_no_first_run() {
    let home = Home::from_fixture("ryubing-flatpak");
    let ryubing = adapter("ryubing", &home);
    let flatpak = ryubing.installs().remove(0);
    assert!(ryubing.first_run_recipe(&flatpak).is_err());

    let home = Home::from_fixture("esde");
    let esde = AdapterRegistry::new(home.path())
        .adapter("esde", &Target::bare(TargetKind::Frontend))
        .expect("an adapter");
    for install in esde.installs() {
        assert!(esde.first_run_recipe(&install).is_err());
    }
}

#[test]
fn a_generic_target_is_first_run_as_its_first_run_table_says() {
    let home = Home::from_fixture("rpcs3");
    let toml = "first_run = { command = [\"~/bin/demo\", \"--config=~/c\", \"~\"] }\n\
                start = [\"~/bin/demo-for-launch\"]\n\
                [paths]\n\"a.ini\" = { path = \"~/a.ini\", format = \"ini\" }\n";
    let adapter = support::homes::adapter_for("demo", toml, home.path());
    let install = adapter.installs().remove(0);

    let recipe = adapter.first_run_recipe(&install).expect("a first run");
    assert_eq!(recipe.start, StartMode::NestedDisplay);
    assert_eq!(recipe.close, CloseMethod::WmDeleteWindow);
    assert_eq!(recipe.writes, WriteMoment::AtStart);
    assert!(recipe.seed.is_empty());
    assert_eq!(adapter.main_config(), None);
    // A `~` expands where it leads a word, as in `[paths]`.
    assert_eq!(
        adapter.first_run_command(&install),
        Some(StartCommand::Program {
            program: home.path().join("bin/demo"),
            args: vec!["--config=~/c".to_owned(), home.path().display().to_string()],
        })
    );
}

#[test]
fn a_generic_flatpak_is_first_run_by_its_app_id_and_one_without_the_table_not_at_all() {
    let home = Home::from_fixture("rpcs3");
    let paths = "[paths]\n\"a.ini\" = { path = \"~/a.ini\", format = \"ini\" }\n";
    let flatpak = support::homes::adapter_for(
        "demo",
        &format!("first_run = {{ flatpak = \"org.demo.Demo\" }}\n{paths}"),
        home.path(),
    );
    assert_eq!(
        flatpak.first_run_command(&flatpak.installs()[0]),
        Some(StartCommand::Flatpak {
            app_id: "org.demo.Demo".to_owned(),
            deployment: None,
        })
    );

    let bare = support::homes::adapter_for("demo", paths, home.path());
    assert!(bare.first_run_recipe(&bare.installs()[0]).is_err());
}
