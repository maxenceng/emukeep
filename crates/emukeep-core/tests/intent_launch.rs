//! The `[launch]` tables of an emulator and of its games, and a generic target's start command:
//! fixture dirs and a fake catalog only.

use emukeep_core::intent::{
    AdapterKind, Intent, NativeKey, Problem, SemanticEntry, TargetCatalog, load,
};

/// Knows dolphin and eden as emulators, with their game ids: six characters and sixteen hex digits.
struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        matches!(target, "dolphin" | "eden").then_some(AdapterKind::Emulator)
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }

    fn game_id_problem(&self, target: &str, id: &str) -> Option<String> {
        let ok = match target {
            "dolphin" => id.len() == 6,
            _ => id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        };
        (!ok).then(|| format!("`{id}` is not a game id of {target}"))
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

fn loaded(files: &[(&str, &str)]) -> Intent {
    load_files(files).1.expect("the intent loads")
}

fn problems(files: &[(&str, &str)]) -> Vec<String> {
    match load_files(files).1 {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

const EMULATOR_LAUNCH: &str = r#"
[launch]
env = { MANGOHUD = "1" }
args = ["--fullscreen"]
flatpak_env = { MANGOHUD = "1" }
before = ["sync-saves", "--quiet"]
"#;

#[test]
fn an_emulators_launch_table_loads_with_env_args_flatpak_env_and_hook() {
    let intent = loaded(&[("emulators/dolphin.toml", EMULATOR_LAUNCH)]);

    let launch = intent.launch_of("dolphin");

    assert_eq!(launch.env.get("MANGOHUD").map(String::as_str), Some("1"));
    assert_eq!(launch.args, ["--fullscreen"]);
    assert_eq!(
        launch.flatpak_env.get("MANGOHUD").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        launch.before.as_deref(),
        Some(&["sync-saves".to_owned(), "--quiet".to_owned()][..])
    );
}

#[test]
fn a_target_with_no_launch_table_launches_with_nothing_added() {
    let intent = loaded(&[("emulators/dolphin.toml", "")]);

    assert_eq!(intent.launch_of("dolphin"), &Default::default());
}

#[test]
fn a_games_launch_table_loads_with_its_rom_glob() {
    let intent = loaded(&[(
        "emulators/dolphin.toml",
        "[game.GALE01.launch]\nrom = \"~/ROMs/gc/Melee*.rvz\"\nenv = { MANGOHUD_CONFIG = \"fps_limit=48\" }\n",
    )]);

    let games = intent.game_launches("dolphin");

    assert_eq!(games.len(), 1);
    assert_eq!(games[0].id, "GALE01");
    assert_eq!(games[0].rom.as_deref(), Some("~/ROMs/gc/Melee*.rvz"));
    assert_eq!(
        games[0]
            .launch
            .env
            .get("MANGOHUD_CONFIG")
            .map(String::as_str),
        Some("fps_limit=48")
    );
}

#[test]
fn a_launch_table_does_not_make_a_logical_file_of_its_own() {
    let intent = loaded(&[(
        "emulators/dolphin.toml",
        "[game.GALE01.launch]\nargs = [\"-b\"]\n[game.GALE01.\"GFX.ini\".Settings]\nx = 1\n",
    )]);

    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn a_generic_target_names_its_start_command() {
    let intent = loaded(&[(
        "emulators/rpcs3.toml",
        "start = [\"/opt/rpcs3/rpcs3\", \"--no-gui\"]\n[paths]\n\"c.yml\" = { path = \"~/c.yml\", format = \"yaml\" }\n",
    )]);

    assert_eq!(
        intent.targets()["rpcs3"].start.as_deref(),
        Some(&["/opt/rpcs3/rpcs3".to_owned(), "--no-gui".to_owned()][..])
    );
}

#[test]
fn a_named_adapter_refuses_a_start_command_it_knows_better() {
    let found = problems(&[("emulators/dolphin.toml", "start = [\"dolphin\"]\n")]);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`start`"), "{found:?}");
    assert!(found[0].contains("generic"), "{found:?}");
}

#[test]
fn bad_launch_fields_are_each_refused_with_their_line() {
    let found = problems(&[(
        "emulators/dolphin.toml",
        "[launch]\nenv = { \"A=B\" = \"1\" }\nargs = [1]\nbefore = []\nrom = \"~/x\"\nunknown = 1\n",
    )]);

    let text = found.join("\n");
    assert!(text.contains("A=B"), "{text}");
    assert!(text.contains("`args`"), "{text}");
    assert!(text.contains("`before` needs a command"), "{text}");
    assert!(text.contains("`rom` is for a game"), "{text}");
    assert!(text.contains("unknown key `unknown`"), "{text}");
}

#[test]
fn a_rom_glob_must_start_at_the_root_or_the_home() {
    let found = problems(&[(
        "emulators/dolphin.toml",
        "[game.GALE01.launch]\nrom = \"Melee*.rvz\"\n",
    )]);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("start it with `/` or `~/`"), "{found:?}");
}

#[test]
fn a_generic_target_has_no_game_launch_tables() {
    let found = problems(&[(
        "emulators/rpcs3.toml",
        "[paths]\n\"c.yml\" = { path = \"~/c.yml\", format = \"yaml\" }\n[game.X.launch]\nargs = [\"-a\"]\n",
    )]);

    assert!(found[0].contains("generic target"), "{found:?}");
}

#[test]
fn one_game_written_twice_is_refused_naming_both_places() {
    let found = problems(&[(
        "emulators/eden.toml",
        "[game.0100ABCD00000000.launch]\nargs = [\"-a\"]\n[game.0100abcd00000000.launch]\nargs = [\"-b\"]\n",
    )]);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("the same game"), "{found:?}");
    assert!(found[0].contains("eden.toml:3"), "{found:?}");
    assert!(found[0].contains("eden.toml:1"), "{found:?}");
}

#[test]
fn two_games_with_the_same_rom_glob_are_refused() {
    let found = problems(&[(
        "emulators/dolphin.toml",
        "[game.GALE01.launch]\nrom = \"~/gc/*.rvz\"\n[game.GALJ01.launch]\nrom = \"~/gc/*.rvz\"\n",
    )]);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("the same ROM glob"), "{found:?}");
}
