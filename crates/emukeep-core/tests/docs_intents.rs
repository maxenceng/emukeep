//! The example intents of the user docs load, name files the emulator has, and the controls listed for
//! each system are the ones the loader takes.
//!
//! In a page checked here, a `toml` block whose first line is `# emukeep.toml` or
//! `# emulators/<name>.toml` is that file of an intent dir. The blocks under one `##` heading are
//! one intent dir, and what they `place` is taken to be in its `files/`.

mod support;

use std::fs;
use std::path::Path;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::intent::{AdapterKind, Intent, Scope, TargetCatalog as _, load};
use emukeep_core::layout::SYSTEMS;
use support::homes::Home;

const PAGES: [(&str, &str); 3] = [
    ("intent.md", include_str!("../../../docs/intent.md")),
    ("emudeck.md", include_str!("../../../docs/emudeck.md")),
    ("update.md", include_str!("../../../docs/update.md")),
];

/// The blocks of one section: where each is written in the intent dir, and its text.
fn blocks(section: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut lines = section.lines();
    while lines.by_ref().any(|line| line == "```toml") {
        let text: Vec<&str> = lines.by_ref().take_while(|line| *line != "```").collect();
        let file = text
            .first()
            .and_then(|line| line.strip_prefix("# "))
            .and_then(|line| line.split_whitespace().next())
            .unwrap_or_default();
        let emulator = file
            .strip_prefix("emulators/")
            .and_then(|name| name.strip_suffix(".toml"));
        assert!(
            file == "emukeep.toml" || emulator.is_some_and(|name| !name.contains('/')),
            "a toml block does not say which file it is:\n{}",
            text.join("\n")
        );
        found.push((file.to_owned(), text.join("\n")));
    }
    found
}

/// The names in the `place = [...]` lists of `text`.
fn placed(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("place = ["))
        .flat_map(|list| list.split('"').skip(1).step_by(2))
        .collect()
}

/// The global entries of `intent` that name a file their emulator does not have, asked of an
/// install in a fixture home: loading takes any file name.
fn unknown_files(intent: &Intent) -> Vec<String> {
    let mut unknown = Vec::new();
    for (name, target) in intent.targets() {
        let catalog = AdapterRegistry::new(Path::new("/path/to/home"));
        if catalog.kind(name) != Some(AdapterKind::Emulator) {
            continue;
        }
        let home = Home::from_fixture(&format!("{name}-native"));
        let registry = AdapterRegistry::on(Host {
            path: vec![home.path().join("usr/bin")],
            flatpak_system: None,
            ..Host::at(home.path())
        });
        let adapter = registry.adapter(name, target).expect("an adapter");
        let installs = adapter.installs();
        assert!(!installs.is_empty(), "no install of {name}");
        for entry in intent.entries_of(name) {
            let has = |file: &str| {
                installs
                    .iter()
                    .any(|install| adapter.file_path(install, file).is_ok())
            };
            if !matches!(entry.scope, Scope::Game { .. }) && !has(&entry.key.file) {
                unknown.push(format!("{name}: {}", entry.key.file));
            }
        }
    }
    unknown
}

#[test]
fn each_system_lists_the_controls_it_has() {
    let page = include_str!("../../../docs/layouts.md");
    for system in SYSTEMS {
        let controls = system.control_names().replace(", ", "`, `");
        let row = format!("| `{}` | `{controls}` |", system.name);
        assert!(
            page.lines().any(|line| line == row),
            "layouts.md lacks:\n{row}"
        );
    }
}

#[test]
fn every_example_intent_loads() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    for (page, text) in PAGES {
        let mut checked = 0;
        for section in text.split("\n## ") {
            let blocks = blocks(section);
            if blocks.is_empty() {
                continue;
            }
            let dir = tempfile::tempdir().expect("temp dir");
            for (file, text) in &blocks {
                let path = dir.path().join(file);
                fs::create_dir_all(path.parent().expect("a parent")).expect("create a folder");
                assert!(
                    !path.exists(),
                    "{page}: two blocks of one section are {file}"
                );
                fs::write(path, text).expect("write a block");
                for name in placed(text) {
                    let content = dir.path().join("files").join(name);
                    fs::create_dir_all(content.parent().expect("a parent")).expect("a folder");
                    fs::write(content, "").expect("write content");
                }
            }
            let title = section.lines().next().unwrap_or_default();
            match load(dir.path(), &registry) {
                Ok(intent) => assert_eq!(unknown_files(&intent), [""; 0], "{page}, `{title}`"),
                Err(problems) => {
                    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
                    panic!("{page}, `{title}`:\n{}", problems.join("\n"));
                }
            }
            checked += 1;
        }
        assert!(checked > 0, "{page} has no example intent");
    }
}
