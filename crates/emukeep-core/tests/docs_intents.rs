//! The example intents of the user docs load.
//!
//! In a page checked here, a `toml` block whose first line is `# emukeep.toml` or
//! `# emulators/<name>.toml` is that file of an intent dir. The blocks under one `##` heading are
//! one intent dir, and what they `place` is taken to be in its `files/`.

use std::fs;
use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::load;

const PAGES: [(&str, &str); 2] = [
    ("intent.md", include_str!("../../../docs/intent.md")),
    ("emudeck.md", include_str!("../../../docs/emudeck.md")),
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
        assert!(
            file.ends_with(".toml"),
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
            if let Err(problems) = load(dir.path(), &registry) {
                let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
                panic!("{page}, `{title}`:\n{}", problems.join("\n"));
            }
            checked += 1;
        }
        assert!(checked > 0, "{page} has no example intent");
    }
}
