//! Loading an intent dir with the adapter registry as the catalog: with no named adapter yet,
//! every target is generic, and what only a generic target declares is checked here.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, TargetKind, load};

fn load_files(files: &[(&str, &str)]) -> (tempfile::TempDir, Result<Intent, Vec<String>>) {
    let dir = tempfile::tempdir().expect("temp dir");
    for (path, contents) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create fixture dir");
        std::fs::write(path, contents).expect("write fixture file");
    }
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let loaded = load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect());
    (dir, loaded)
}

const RPCS3_PATHS: &str =
    "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n";

/// Loads an rpcs3 generic target: `top` are keys before `[paths]`, `tables` follow it.
fn load_rpcs3(top: &str, tables: &str) -> Result<Intent, Vec<String>> {
    let text = format!("{top}{RPCS3_PATHS}{tables}");
    load_files(&[("emulators/rpcs3.toml", &text)]).1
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
fn with_no_named_adapter_every_target_with_paths_is_generic() {
    let (_dir, loaded) = load_files(&[(
        "emulators/dolphin.toml",
        "[paths]\n\"GFX.ini\" = { path = \"~/.config/dolphin-emu/GFX.ini\", format = \"ini\" }\n",
    )]);
    assert_eq!(
        loaded.expect("loads").targets()["dolphin"].kind,
        TargetKind::Generic
    );
}

#[test]
fn a_target_with_no_paths_and_no_named_adapter_is_refused() {
    let (_dir, loaded) =
        load_files(&[("emulators/dolphin.toml", "[\"GFX.ini\".Settings]\nx = 1\n")]);
    assert_eq!(
        loaded.expect_err("refused"),
        [
            "emulators/dolphin.toml:1: no named adapter is `dolphin`: rename the file to a known emulator, or declare its files in [paths] for the generic file adapter"
        ]
    );
}

#[test]
fn a_content_dir_that_is_not_rooted_at_slash_or_home_is_refused() {
    for dir in ["rpcs3/patches", "~user/patches", "./patches"] {
        let found = load_rpcs3(&format!("content_dir = \"{dir}\"\n"), "").expect_err(dir);
        assert_eq!(
            found,
            [format!(
                "emulators/rpcs3.toml:1: content_dir `{dir}` is relative: start it with `/` or `~/`"
            )]
        );
    }
    for dir in ["/srv/patches", "~/patches", "~"] {
        load_rpcs3(&format!("content_dir = \"{dir}\"\n"), "").expect(dir);
    }
}
