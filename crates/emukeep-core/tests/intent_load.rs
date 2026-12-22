//! Loading an intent dir: fixture dirs and a fake catalog only, never a real `~/.config`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use emukeep_core::intent::{
    AdapterKind, Aspect, Content, Device, Element, GpuClass, Hotkey, Intent, NativeKey, Nintendo,
    Problem, RenderTarget, Scope, SemanticEntry, Setting, TargetCatalog, TargetKind, Value, load,
};

/// Knows dolphin, retroarch and cemu as emulators, emudeck and esde as frontends.
/// A display profile with a render target writes dolphin's `GFX.ini › Settings › InternalResolution`;
/// a GameCube layout writes dolphin's `GCPadNew.ini › GCPad1 › Buttons/A`.
struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        match target {
            "dolphin" | "retroarch" | "cemu" => Some(AdapterKind::Emulator),
            "emudeck" | "esde" => Some(AdapterKind::Frontend),
            _ => None,
        }
    }

    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey> {
        match (target, entry) {
            ("dolphin", SemanticEntry::Profile(profile)) if profile.target.is_some() => {
                vec![NativeKey::new(
                    "GFX.ini",
                    Some("Settings"),
                    "InternalResolution",
                )]
            }
            ("dolphin", SemanticEntry::Layout(layout)) if layout.system == "gamecube" => {
                vec![NativeKey::new("GCPadNew.ini", Some("GCPad1"), "Buttons/A")]
            }
            _ => Vec::new(),
        }
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Writes `files` (relative path, contents) into a fresh temp dir and loads it.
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

fn problems(files: &[(&str, &str)]) -> Vec<String> {
    match load_files(files).1 {
        Ok(_) => panic!("expected the intent to be refused"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

fn setting(intent: &Intent, target: &str, scope: &Scope, key: &NativeKey) -> Option<Setting> {
    intent
        .entries()
        .iter()
        .find(|e| e.target == target && &e.scope == scope && &e.key == key)
        .map(|e| e.setting.clone())
}

#[test]
fn a_fixture_with_every_entry_kind_loads_into_the_model() {
    let intent = load(&fixture("full"), &FakeCatalog).unwrap();
    let res = NativeKey::new("GFX.ini", Some("Settings"), "InternalResolution");

    // global native entries, of each value type, and unset
    assert_eq!(
        setting(
            &intent,
            "dolphin",
            &Scope::Global,
            &NativeKey::new("GFX.ini", Some("Settings"), "ShaderCompilationMode")
        ),
        Some(Setting::Set(Value::Integer(2)))
    );
    assert_eq!(
        setting(
            &intent,
            "dolphin",
            &Scope::Global,
            &NativeKey::new("Dolphin.ini", Some("Core"), "CPUThread")
        ),
        Some(Setting::Set(Value::Boolean(true)))
    );
    assert_eq!(
        setting(
            &intent,
            "dolphin",
            &Scope::Global,
            &NativeKey::new("Dolphin.ini", Some("Core"), "EmulationSpeed")
        ),
        Some(Setting::Set(Value::Float(1.5)))
    );
    assert_eq!(
        setting(
            &intent,
            "dolphin",
            &Scope::Global,
            &NativeKey::new("GFX.ini", Some("Settings"), "EFBScale")
        ),
        Some(Setting::Unset)
    );

    // sectionless file keys
    assert_eq!(
        setting(
            &intent,
            "retroarch",
            &Scope::Global,
            &NativeKey::new("retroarch.cfg", None, "video_driver")
        ),
        Some(Setting::Set(Value::String("vulkan".into())))
    );
    assert_eq!(
        setting(
            &intent,
            "retroarch",
            &Scope::Global,
            &NativeKey::new("retroarch.cfg", None, "menu_show_load_content_animation")
        ),
        Some(Setting::Unset)
    );

    // per-game entries with a label, allowed on a key a profile writes
    let melee = Scope::Game {
        id: "GALE01".into(),
        label: Some("Melee".into()),
    };
    assert_eq!(
        setting(&intent, "dolphin", &melee, &res),
        Some(Setting::Set(Value::Integer(4)))
    );

    // display profiles, in file order, with profile-scoped native entries
    let names: Vec<&str> = intent.profiles().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["desktop", "deck", "default"]);
    let desktop = &intent.profiles()[0];
    assert_eq!(desktop.matcher.device, Some(Device::Desktop));
    assert_eq!(desktop.matcher.min_height, Some(1440));
    assert_eq!(desktop.matcher.aspect, Some((21, 9)));
    assert_eq!(desktop.matcher.gpu, Some(GpuClass::Discrete));
    assert_eq!(desktop.target, Some(RenderTarget::Height(1440)));
    assert_eq!(desktop.aspect, Some(Aspect::Display));
    assert_eq!(intent.profiles()[1].docked, Some(false));
    assert_eq!(intent.profiles()[2].target, Some(RenderTarget::Display));
    assert_eq!(
        setting(
            &intent,
            "dolphin",
            &Scope::Profile("desktop".into()),
            &NativeKey::new("GFX.ini", Some("Settings"), "MSAA")
        ),
        Some(Setting::Set(Value::String("0x00000004".into())))
    );

    // layouts, with family and game overrides
    let gamecube = &intent.layouts()[0];
    assert_eq!(gamecube.system, "gamecube");
    assert_eq!(gamecube.nintendo, Some(Nintendo::Positions));
    assert_eq!(gamecube.controls.get("a"), Some(&Element::South));
    assert_eq!(
        gamecube.controls.get("main_stick"),
        Some(&Element::LeftStick)
    );
    assert_eq!(
        gamecube
            .families
            .get("steam")
            .map(|changes| &changes.controls),
        Some(&BTreeMap::from([("z".to_owned(), Element::Paddle1)]))
    );
    assert_eq!(
        gamecube
            .games
            .get("GALE01")
            .map(|changes| &changes.controls),
        Some(&BTreeMap::from([("z".to_owned(), Element::L1)]))
    );

    // the hotkey set and the player order
    let hotkeys = intent.hotkeys().expect("a hotkey set");
    assert_eq!(
        hotkeys.combos.get(&Hotkey::Quit),
        Some(&vec![Element::Back, Element::Guide])
    );
    assert_eq!(intent.players(), ["playstation", "steam"]);

    // frontend entries
    assert_eq!(intent.targets()["emudeck"].kind, TargetKind::Frontend);
    assert_eq!(
        setting(
            &intent,
            "emudeck",
            &Scope::Global,
            &NativeKey::new("settings.sh", None, "doSetupDolphin")
        ),
        Some(Setting::Set(Value::Boolean(false)))
    );

    // content files
    let content: Vec<(&str, &Scope, &Content)> = intent
        .content()
        .iter()
        .map(|c| (c.target.as_str(), &c.scope, &c.content))
        .collect();
    assert!(content.contains(&(
        "dolphin",
        &Scope::Global,
        &Content::Place("dolphin/GALE01.ini".into())
    )));
    assert!(content.contains(&("dolphin", &melee, &Content::Enable("60 fps".into()))));
    assert!(content.contains(&(
        "cemu",
        &Scope::Global,
        &Content::Place("cemu/graphicPacks/BotW_60fps".into())
    )));

    // a generic target with [paths]
    let rpcs3 = &intent.targets()["rpcs3"];
    assert_eq!(rpcs3.kind, TargetKind::Generic);
    assert_eq!(rpcs3.paths["config.yml"].path, "~/.config/rpcs3/config.yml");
    assert_eq!(
        setting(
            &intent,
            "rpcs3",
            &Scope::Global,
            &NativeKey::new("config.yml", Some("Video"), "Frame limit")
        ),
        Some(Setting::Set(Value::String("Auto".into())))
    );
}

#[test]
fn every_problem_is_reported_in_one_go_with_its_file_and_line() {
    let found = problems(&[
        (
            "emukeep.toml",
            "[profile.default]\ntarget = \"display\"\n\n[hotkey]\nquit = 1\n",
        ),
        (
            "emulators/dolphin.toml",
            "[\"GFX.ini\".Settings\nMSAA = 1\n",
        ),
        ("emulators/rpcs4.toml", "[\"config.yml\".Video]\nx = 1\n"),
        (
            "emulators/retroarch.toml",
            "[\"retroarch.cfg\"]\nlast_run = 2026-12-10T10:00:00Z\n",
        ),
    ]);

    assert_eq!(found.len(), 4, "{found:#?}");
    assert!(found[0].starts_with("emukeep.toml:4: unknown table `hotkey`"));
    assert!(found[1].starts_with("emulators/dolphin.toml:1: TOML syntax error"));
    assert!(
        found[2]
            .starts_with("emulators/retroarch.toml:2: `retroarch.cfg › last_run` is a datetime")
    );
    assert!(found[3].starts_with("emulators/rpcs4.toml:1: no named adapter is `rpcs4`"));
}

#[test]
fn a_problem_returns_no_intent() {
    let (_dir, loaded) = load_files(&[("emukeep.toml", "[hotkey]\n")]);
    assert!(loaded.is_err());
}

#[test]
fn an_empty_intent_dir_is_a_valid_empty_intent() {
    let (_dir, loaded) = load_files(&[]);
    let intent = loaded.unwrap();
    assert!(intent.entries().is_empty());
    assert!(intent.profiles().is_empty());
}

#[test]
fn a_key_set_globally_and_in_a_profile_is_refused_naming_both() {
    let found = problems(&[
        (
            "emukeep.toml",
            "[profile.default]\n[profile.default.dolphin.\"GFX.ini\".Settings]\nMSAA = 2\n",
        ),
        (
            "emulators/dolphin.toml",
            "[\"GFX.ini\".Settings]\nMSAA = 4\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "emukeep.toml:3: `GFX.ini › Settings › MSAA` of `dolphin` is set in profile `default` and globally: \
          a key set in a profile may not also be set globally (also at emulators/dolphin.toml:2)"
        ]
    );
}

#[test]
fn a_per_game_entry_may_set_a_key_that_is_global_and_profile_scoped_elsewhere() {
    let (_dir, loaded) = load_files(&[
        (
            "emukeep.toml",
            "[profile.default]\n[profile.default.dolphin.\"GFX.ini\".Settings]\nMSAA = 2\n",
        ),
        (
            "emulators/dolphin.toml",
            "[\"GFX.ini\".Settings]\nAnisotropy = 4\n\
             [game.GALE01.\"GFX.ini\".Settings]\nMSAA = 8\nAnisotropy = 0\n",
        ),
    ]);
    loaded.unwrap();
}

#[test]
fn a_native_and_a_semantic_entry_on_one_key_are_refused_naming_both() {
    let found = problems(&[
        ("emukeep.toml", "[layout.gamecube]\na = \"south\"\n"),
        (
            "emulators/dolphin.toml",
            "[\"GCPadNew.ini\".GCPad1]\n\"Buttons/A\" = \"`Button 0`\"\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "emulators/dolphin.toml:2: `GCPadNew.ini › GCPad1 › Buttons/A` of `dolphin` is set globally \
          and also written by layout `gamecube`: keep one of the two (also at emukeep.toml:1)"
        ]
    );
}

#[test]
fn profiles_without_a_default_are_refused() {
    let found = problems(&[("emukeep.toml", "[profile.desktop]\ntarget = \"1440p\"\n")]);
    assert_eq!(
        found,
        [
            "emukeep.toml:1: display profiles are defined but none is named `default`, which is used when none matches"
        ]
    );
}

#[test]
fn a_place_outside_files_or_missing_is_refused() {
    let found = problems(&[
        (
            "emulators/dolphin.toml",
            "place = [\"dolphin/missing.ini\", \"../secret\", \"/etc/passwd\", \"dolphin/../../x\", \".\"]\n",
        ),
        (
            "emulators/cemu.toml",
            "[game.0005000010101C00]\nplace = [\"cemu/none\"]\n",
        ),
    ]);

    assert_eq!(
        found,
        [
            "emulators/cemu.toml:2: files/cemu/none does not exist",
            "emulators/dolphin.toml:1: files/dolphin/missing.ini does not exist",
            "emulators/dolphin.toml:1: `../secret` escapes files/: give a relative path inside it",
            "emulators/dolphin.toml:1: `/etc/passwd` escapes files/: give a relative path inside it",
            "emulators/dolphin.toml:1: `dolphin/../../x` escapes files/: give a relative path inside it",
            "emulators/dolphin.toml:1: `.` escapes files/: give a relative path inside it",
        ]
    );
}

#[test]
fn a_generic_target_only_takes_the_files_it_declares() {
    let found = problems(&[(
        "emulators/rpcs3.toml",
        "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
         [\"vfs.yml\"]\nx = 1\n",
    )]);
    assert_eq!(
        found,
        ["emulators/rpcs3.toml:4: `vfs.yml` is not a file of `rpcs3`: declare it in its [paths]"]
    );
}

#[test]
fn an_unknown_element_in_a_layout_is_refused() {
    let found = problems(&[("emukeep.toml", "[layout.gamecube]\na = \"cross\"\n")]);
    assert_eq!(
        found,
        [
            "emukeep.toml:2: `a` is `cross`: expected an SDL3 positional element such as south, l1 or left_stick"
        ]
    );
}

#[test]
fn a_symlink_under_files_pointing_outside_is_refused() {
    let outside = tempfile::tempdir().expect("temp dir");
    std::fs::write(outside.path().join("secret"), "").expect("write outside file");
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir_all(dir.path().join("files")).expect("files dir");
    std::os::unix::fs::symlink(outside.path().join("secret"), dir.path().join("files/link"))
        .expect("symlink");
    std::fs::create_dir_all(dir.path().join("emulators")).expect("emulators dir");
    std::fs::write(
        dir.path().join("emulators/dolphin.toml"),
        "place = [\"link\"]\n",
    )
    .expect("write emulator file");

    let found: Vec<String> = load(dir.path(), &FakeCatalog)
        .expect_err("refused")
        .iter()
        .map(ToString::to_string)
        .collect();

    assert_eq!(
        found,
        [
            "emulators/dolphin.toml:1: `link` escapes files/ through a symlink: place the file itself"
        ]
    );
}

#[test]
fn an_empty_place_or_enable_is_refused() {
    let found = problems(&[(
        "emulators/dolphin.toml",
        "place = [\"\"]\nenable = [\"\"]\n",
    )]);
    assert_eq!(
        found,
        [
            "emulators/dolphin.toml:1: `place` entries must not be empty",
            "emulators/dolphin.toml:2: `enable` entries must not be empty",
        ]
    );
}

#[test]
fn an_unreadable_emulators_dir_is_refused_not_skipped() {
    let found = problems(&[("emulators", "not a dir")]);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with("emulators:1: cannot be read: "),
        "{found:?}"
    );
}

#[test]
fn a_bad_paths_format_is_one_problem_not_three() {
    let found = problems(&[(
        "emulators/rpcs3.toml",
        "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yml\" }\n\
         [\"config.yml\"]\nx = 1\n",
    )]);
    assert_eq!(
        found,
        ["emulators/rpcs3.toml:2: unknown format `yml`: expected ini, yaml, json or toml"]
    );
}

#[test]
fn target_shape_refusals() {
    let found = problems(&[
        (
            "emulators/dolphin.toml",
            "[paths]\n\"GFX.ini\" = { path = \"x\", format = \"ini\" }\n",
        ),
        (
            "emulators/emudeck.toml",
            "[\"settings.sh\"]\ndoSetupDolphin = false\n",
        ),
        (
            "emulators/rpcs3.toml",
            "[paths]\n\"config.yml\" = { path = \"x\", format = \"yaml\" }\n[game.BLES00001]\nlabel = \"x\"\n",
        ),
        (
            "emulators/retroarch.toml",
            "[\"retroarch.cfg\".a.b]\nc = 1\n",
        ),
    ]);
    assert_eq!(
        found,
        [
            "emulators/dolphin.toml:1: `dolphin` has a named adapter, which knows its files: [paths] is only for targets the generic file adapter handles",
            "emulators/emudeck.toml:1: `emudeck` is a frontend: its entries go under [frontend.emudeck] in emukeep.toml",
            "emulators/retroarch.toml:1: `retroarch.cfg › a › b` is a table: sections nest one level, and only `{ unset = true }` is a table value",
            "emulators/rpcs3.toml:3: `rpcs3` is a generic target, which has no per-game entries",
        ]
    );
}

#[test]
fn profile_match_refusals() {
    let found = problems(&[(
        "emukeep.toml",
        "[profile.default]\nmatch = { device = \"laptop\", screen = 1 }\n\
         [profile.big]\nmatch = { min_height = 2160, max_height = 1080 }\n",
    )]);
    assert_eq!(
        found,
        [
            "emukeep.toml:2: `device` is `laptop`: expected deck-handheld, deck-docked or desktop",
            "emukeep.toml:2: unknown key `screen` in match: expected device, min_height, max_height, aspect or gpu",
            "emukeep.toml:4: min_height 2160 is above max_height 1080: the profile can never match",
        ]
    );
}

#[test]
fn a_named_adapter_does_not_take_a_process_or_content_dir() {
    let found = problems(&[(
        "emulators/dolphin.toml",
        "content_dir = \"~/x\"\n[process]\nname = \"dolphin-emu\"\n",
    )]);
    assert_eq!(
        found,
        [
            "emulators/dolphin.toml:1: `content_dir` is only for targets the generic file adapter handles: `dolphin` has a named adapter, which knows its own",
            "emulators/dolphin.toml:2: `process` is only for targets the generic file adapter handles: `dolphin` has a named adapter, which knows its own",
        ]
    );
}

#[test]
fn the_intent_knows_the_files_dir_content_is_placed_from() {
    let (dir, loaded) = load_files(&[("emukeep.toml", "")]);

    let intent = loaded.expect("loads");

    assert_eq!(intent.files_dir(), dir.path().join("files"));
}
