//! The `[update.<emulator>]` tables of `emukeep.toml`: the channel an emulator updates from and an
//! optional pin. Fixture dirs and a fake catalog only.

use emukeep_core::intent::{
    AdapterKind, Intent, NativeKey, Problem, SemanticEntry, TargetCatalog, load,
};

/// Knows cemu and ryubing as emulators and es-de as a frontend.
struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        match target {
            "cemu" | "ryubing" => Some(AdapterKind::Emulator),
            "es-de" => Some(AdapterKind::Frontend),
            _ => None,
        }
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }
}

fn load_files(files: &[(&str, &str)]) -> (tempfile::TempDir, Result<Intent, Vec<Problem>>) {
    let dir = tempfile::tempdir().expect("temp dir");
    for (path, contents) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create fixture dir");
        std::fs::write(path, contents).expect("write fixture file");
    }
    let loaded = load(dir.path(), &FakeCatalog);
    (dir, loaded)
}

fn loaded(shared: &str) -> Intent {
    load_files(&[("emukeep.toml", shared)])
        .1
        .expect("the intent loads")
}

fn problems(shared: &str) -> Vec<String> {
    match load_files(&[("emukeep.toml", shared)]).1 {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn an_emulator_with_no_update_table_updates_from_stable_unpinned() {
    let intent = loaded("");

    let channel = intent.update_channel("cemu");

    assert_eq!(channel.name, "stable");
    assert_eq!(channel.pin, None);
}

#[test]
fn a_channel_and_a_pin_load_per_emulator() {
    let intent = loaded(
        "[update.ryubing]\nchannel = \"canary\"\n\n[update.cemu]\nchannel = \"stable\"\npin = \"2.6\"\n",
    );

    assert_eq!(intent.update_channel("ryubing").name, "canary");
    assert_eq!(intent.update_channel("ryubing").pin, None);
    assert_eq!(intent.update_channel("cemu").pin.as_deref(), Some("2.6"));
}

#[test]
fn a_table_with_only_a_pin_keeps_the_default_channel() {
    let intent = loaded("[update.cemu]\npin = \"2.6\"\n");

    assert_eq!(intent.update_channel("cemu").name, "stable");
    assert_eq!(intent.update_channel("cemu").pin.as_deref(), Some("2.6"));
}

#[test]
fn a_channel_is_named_only_when_the_table_says_it() {
    let intent = loaded("[update.cemu]\npin = \"2.6\"\n\n[update.ryubing]\nchannel = \"stable\"\n");

    assert!(!loaded("").update_channel("cemu").named);
    assert!(!intent.update_channel("cemu").named);
    assert!(intent.update_channel("ryubing").named);
}

#[test]
fn an_update_table_for_a_target_that_is_no_emulator_is_refused() {
    let lines =
        problems("[update.es-de]\nchannel = \"stable\"\n\n[update.nothing]\nchannel = \"x\"\n");

    assert!(
        lines
            .iter()
            .any(|line| line.contains("es-de") && line.contains("emulator")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("nothing")),
        "{lines:?}"
    );
}

#[test]
fn an_empty_channel_an_unknown_key_and_a_non_string_are_refused_with_their_line() {
    let lines = problems(
        "[update.cemu]\nchannel = \"\"\n\n[update.ryubing]\nchanel = \"canary\"\npin = 3\n",
    );

    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("emukeep.toml:2") && l.contains("channel")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("emukeep.toml:5") && l.contains("chanel")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("emukeep.toml:6") && l.contains("pin")),
        "{lines:?}"
    );
}
