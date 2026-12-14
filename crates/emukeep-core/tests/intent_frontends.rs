//! Loading the frontends the registry knows: EmuDeck's native entries on its two files, and
//! ES-DE, which takes `place` entries only.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Content, Intent, NativeKey, Scope, Setting, TargetKind, Value, load};

fn load_files(files: &[(&str, &str)]) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (path, contents) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create fixture dir");
        std::fs::write(path, contents).expect("write fixture file");
    }
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

#[test]
fn place_entries_under_a_frontend_are_global_content_of_it() {
    let intent = load_files(&[
        (
            "emukeep.toml",
            "[frontend.esde]\nplace = [\"es_systems.xml\", \"./es_find_rules.xml\"]\n",
        ),
        ("files/es_systems.xml", "<systemList/>"),
        ("files/es_find_rules.xml", "<ruleList/>"),
    ])
    .expect("loads");

    assert_eq!(intent.targets()["esde"].kind, TargetKind::Frontend);
    let placed: Vec<_> = intent
        .content()
        .iter()
        .map(|c| (c.target.as_str(), &c.scope, &c.content))
        .collect();
    assert_eq!(
        placed,
        [
            (
                "esde",
                &Scope::Global,
                &Content::Place("es_systems.xml".into())
            ),
            (
                "esde",
                &Scope::Global,
                &Content::Place("./es_find_rules.xml".into())
            ),
        ]
    );
}

#[test]
fn a_place_entry_of_a_frontend_is_checked_like_any_other() {
    let found = load_files(&[(
        "emukeep.toml",
        "[frontend.esde]\nplace = [\"../es_systems.xml\", \"missing.xml\"]\n",
    )])
    .expect_err("refused");

    assert_eq!(
        found,
        [
            "emukeep.toml:2: `../es_systems.xml` escapes files/: give a relative path inside it",
            "emukeep.toml:2: files/missing.xml does not exist",
        ]
    );
}

#[test]
fn a_native_entry_for_es_de_is_refused_because_it_takes_content_files_only() {
    let found = load_files(&[(
        "emukeep.toml",
        "[frontend.esde.\"es_settings.xml\"]\nScraper = \"x\"\n\n[frontend.esde.\"es_settings.xml\".Section]\nKey = 1\n",
    )])
    .expect_err("refused");

    assert_eq!(
        found,
        [
            "emukeep.toml:2: `esde` takes content files only: `es_settings.xml › Scraper` is a native entry, which has nothing to write in it; `place` files from files/ instead",
            "emukeep.toml:5: `esde` takes content files only: `es_settings.xml › Section › Key` is a native entry, which has nothing to write in it; `place` files from files/ instead",
        ]
    );
}

#[test]
fn a_native_entry_for_es_de_in_a_profile_is_refused_too() {
    let found = load_files(&[(
        "emukeep.toml",
        "[profile.default]\n\n[profile.default.esde.\"es_settings.xml\"]\nScraper = \"x\"\n",
    )])
    .expect_err("refused");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("`esde` takes content files only"),
        "{found:?}"
    );
}

#[test]
fn emudeck_takes_native_entries_on_its_two_files() {
    let intent = load_files(&[(
        "emukeep.toml",
        "[frontend.emudeck.\"settings.json\".automap]\ndolphin = false\n\n[frontend.emudeck.\"settings.sh\"]\nautoMapCemu = false\n",
    )])
    .expect("loads");

    let entries: Vec<_> = intent
        .entries()
        .iter()
        .map(|e| (e.target.as_str(), e.key.to_string(), e.setting.clone()))
        .collect();
    assert_eq!(
        entries,
        [
            (
                "emudeck",
                NativeKey::new("settings.json", Some("automap"), "dolphin").to_string(),
                Setting::Set(Value::Boolean(false))
            ),
            (
                "emudeck",
                NativeKey::new("settings.sh", None, "autoMapCemu").to_string(),
                Setting::Set(Value::Boolean(false))
            ),
        ]
    );
}

#[test]
fn a_mirrored_key_and_its_twin_both_set_are_refused_at_load() {
    let found = load_files(&[(
        "emukeep.toml",
        "[frontend.emudeck.\"settings.json\".automap]\ndolphin = false\n\n[frontend.emudeck.\"settings.sh\"]\nautoMapDolphin = true\n",
    )])
    .expect_err("refused");

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("emukeep.toml:5:") && found[0].contains("keep one of the two"),
        "{found:?}"
    );
}

#[test]
fn enable_under_a_frontend_is_refused_since_a_frontend_only_places_files() {
    let found = load_files(&[
        (
            "emukeep.toml",
            "[frontend.esde]\nenable = [\"es_systems.xml\"]\n",
        ),
        ("files/es_systems.xml", "<systemList/>"),
    ])
    .expect_err("refused");

    assert_eq!(
        found,
        [
            "emukeep.toml:2: `esde` is a frontend, which only takes files it places: `place` them instead of `enable`"
        ]
    );
}

#[test]
fn a_frontend_the_registry_does_not_know_is_still_refused() {
    let found =
        load_files(&[("emukeep.toml", "[frontend.pegasus]\nplace = []\n")]).expect_err("refused");

    assert_eq!(
        found,
        ["emukeep.toml:1: no frontend adapter is named `pegasus`"]
    );
}
