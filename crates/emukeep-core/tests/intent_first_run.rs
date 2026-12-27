//! The `[first_run]` table of a generic target: fixture dirs and a fake catalog only.

use emukeep_core::intent::{
    AdapterKind, FirstRunStart, Intent, NativeKey, Problem, SemanticEntry, TargetCatalog, load,
};

/// Knows dolphin, which has a named adapter, and rpcs3, a named adapter that declares paths.
struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        matches!(target, "dolphin" | "rpcs3").then_some(AdapterKind::Emulator)
    }

    fn declares_paths(&self, target: &str) -> bool {
        target == "rpcs3"
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }

    fn game_id_problem(&self, _: &str, _: &str) -> Option<String> {
        None
    }
}

const PATHS: &str = "[paths]\n\"a.ini\" = { path = \"~/.config/demo/a.ini\", format = \"ini\" }\n";

fn load_one(name: &str, contents: &str) -> Result<Intent, Vec<Problem>> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("emulators").join(format!("{name}.toml"));
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create fixture dir");
    std::fs::write(path, contents).expect("write fixture file");
    load(dir.path(), &FakeCatalog)
}

fn first_run(table: &str) -> Option<FirstRunStart> {
    let intent = load_one("demo", &format!("{table}{PATHS}")).expect("the intent loads");
    intent.targets()["demo"].first_run.clone()
}

fn problems(name: &str, contents: &str) -> Vec<String> {
    match load_one(name, contents) {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn a_command_or_a_flatpak_app_id_says_how_to_first_run_a_generic_target() {
    assert_eq!(
        first_run("first_run = { command = [\"~/bin/demo\", \"--quit\"] }\n"),
        Some(FirstRunStart::Command(vec![
            "~/bin/demo".to_owned(),
            "--quit".to_owned()
        ]))
    );
    assert_eq!(
        first_run("first_run = { flatpak = \"org.ppsspp.PPSSPP\" }\n"),
        Some(FirstRunStart::Flatpak("org.ppsspp.PPSSPP".to_owned()))
    );
    assert_eq!(first_run(""), None);
}

#[test]
fn a_first_run_with_both_neither_or_an_unknown_key_is_refused_where_it_is() {
    for (table, message) in [
        (
            "first_run = { command = [\"demo\"], flatpak = \"a.b.C\" }\n",
            "emulators/demo.toml:1: [first_run] has both `command` and `flatpak`: give one of them",
        ),
        (
            "first_run = {}\n",
            "emulators/demo.toml:1: [first_run] needs a `command` (a program and its arguments) or a `flatpak` app id",
        ),
        (
            "[first_run]\ncommnad = [\"demo\"]\n",
            "emulators/demo.toml:2: unknown key `commnad` in [first_run]: expected command or flatpak",
        ),
        (
            "first_run = { command = [] }\n",
            "emulators/demo.toml:1: `command` needs a program: write [program, arguments...]",
        ),
        (
            "first_run = { flatpak = \"\" }\n",
            "emulators/demo.toml:1: `flatpak` needs an app id",
        ),
    ] {
        let found = problems("demo", &format!("{table}{PATHS}"));
        assert_eq!(found, [message], "{table}");
    }
}

#[test]
fn a_named_adapter_refuses_a_first_run_even_one_that_declares_paths() {
    for name in ["dolphin", "rpcs3"] {
        assert_eq!(
            problems(name, "first_run = { flatpak = \"a.b.C\" }\n"),
            [format!(
                "emulators/{name}.toml:1: `first_run` is only for targets the generic file adapter handles: `{name}` has a named adapter, which knows its own"
            )]
        );
    }
}
