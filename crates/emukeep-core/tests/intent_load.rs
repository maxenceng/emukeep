//! Loading an intent dir: fixture dirs and a fake catalog only, never a real `~/.config`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use emukeep_core::intent::{
    AdapterKind, Aspect, Content, Device, Element, GpuClass, Intent, NativeKey, NintendoButtons,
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
    assert_eq!(gamecube.nintendo, Some(NintendoButtons::Positions));
    assert_eq!(gamecube.controls.get("A"), Some(&Element::South));
    assert_eq!(gamecube.controls.get("Stick"), Some(&Element::LeftStick));
    assert_eq!(
        gamecube.families.get("deck"),
        Some(&BTreeMap::from([("Z".to_owned(), Element::Paddle1)]))
    );
    assert_eq!(
        gamecube.games.get("GALE01"),
        Some(&BTreeMap::from([("Z".to_owned(), Element::L1)]))
    );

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
        ("emukeep.toml", "[layout.gamecube]\nA = \"south\"\n"),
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
    let found = problems(&[("emukeep.toml", "[layout.gamecube]\nA = \"cross\"\n")]);
    assert_eq!(
        found,
        [
            "emukeep.toml:2: `A` is `cross`: expected an SDL3 positional element such as south, l1 or left_stick"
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

const RPCS3_PATHS: &str =
    "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n";

/// Loads an rpcs3 generic target: `top` are keys before `[paths]`, `tables` follow it.
fn load_rpcs3(top: &str, tables: &str) -> Result<Intent, Vec<String>> {
    let text = format!("{top}{RPCS3_PATHS}{tables}");
    load_files(&[("emulators/rpcs3.toml", &text)])
        .1
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

#[test]
fn enabling_on_a_generic_target_is_refused_because_enabling_needs_a_named_adapter() {
    let found = load_rpcs3("enable = [\"60 fps\"]\n", "").expect_err("refused");
    assert_eq!(
        found,
        [
            "emulators/rpcs3.toml:1: `enable` of `60 fps` needs a named adapter: a generic target has no format knowledge to turn it on; `place` the file instead"
        ]
    );
}

/// `load_rpcs3` with a content file `patches/x.yml` under files/.
fn load_rpcs3_with_a_file(top: &str, tables: &str) -> Result<Intent, Vec<String>> {
    let text = format!("{top}{RPCS3_PATHS}{tables}");
    load_files(&[
        ("emulators/rpcs3.toml", &text),
        ("files/patches/x.yml", "Version: 1.2\n"),
    ])
    .1
    .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

#[test]
fn placing_on_a_generic_target_without_a_content_dir_is_refused_naming_the_entry() {
    let found = load_rpcs3_with_a_file("place = [\"patches/x.yml\"]\n", "").expect_err("refused");
    assert_eq!(
        found,
        [
            "emulators/rpcs3.toml:1: `place` of `patches/x.yml` needs a `content_dir`: declare the folder `rpcs3` reads content from"
        ]
    );
}

#[test]
fn a_generic_target_with_a_content_dir_may_place_files() {
    let intent = load_rpcs3_with_a_file(
        "content_dir = \"~/.config/rpcs3/patches\"\nplace = [\"patches/x.yml\"]\n",
        "",
    )
    .expect("loads");
    let rpcs3 = &intent.targets()["rpcs3"];
    assert_eq!(
        rpcs3.content_dir.as_deref(),
        Some("~/.config/rpcs3/patches")
    );
    assert_eq!(intent.content().len(), 1);
}

#[test]
fn a_generic_target_may_declare_its_process_by_name_and_flatpak_app_id() {
    let intent = load_rpcs3(
        "",
        "[process]\nname = \"rpcs3\"\nflatpak = \"net.rpcs3.RPCS3\"\n",
    )
    .expect("loads");
    let process = intent.targets()["rpcs3"]
        .process
        .as_ref()
        .expect("a process");
    assert_eq!(process.name.as_deref(), Some("rpcs3"));
    assert_eq!(process.flatpak.as_deref(), Some("net.rpcs3.RPCS3"));

    let only_name = load_rpcs3("", "[process]\nname = \"rpcs3\"\n").expect("loads");
    assert_eq!(
        only_name.targets()["rpcs3"]
            .process
            .as_ref()
            .expect("a process")
            .flatpak,
        None
    );
}

#[test]
fn a_process_that_names_nothing_or_is_misspelt_is_refused() {
    assert_eq!(
        load_rpcs3("", "[process]\n").expect_err("refused"),
        ["emulators/rpcs3.toml:3: [process] needs a `name`, a `flatpak` app id, or both"]
    );
    assert_eq!(
        load_rpcs3("", "[process]\nname = \"rpcs3\"\napp = \"x\"\n").expect_err("refused"),
        ["emulators/rpcs3.toml:5: unknown key `app` in [process]: expected name and flatpak"]
    );
    assert_eq!(
        load_rpcs3("", "[process]\nname = 3\n")
            .expect_err("refused")
            .len(),
        1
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
