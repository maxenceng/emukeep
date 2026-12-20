//! Loading an intent that names RetroArch, with the adapter registry as the catalog.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::{Intent, NativeKey, SemanticEntry, TargetCatalog, load};

fn files(emukeep: &str, retroarch: &str) -> Result<Intent, Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    for (name, text) in [
        ("emukeep.toml", emukeep),
        ("emulators/retroarch.toml", retroarch),
    ] {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        std::fs::write(path, text).expect("write an intent file");
    }
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    load(dir.path(), &registry)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

const PROFILE: &str = "[profile.default]\ntarget = \"display\"\naspect = \"display\"\n";

#[test]
fn a_game_named_by_its_content_file_name_loads() {
    let toml = "[game.\"Sonic Adventure (USA)\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n";
    let intent = files("", toml).expect("loads");
    assert_eq!(intent.entries().len(), 1);
}

#[test]
fn an_id_that_is_empty_or_holds_a_slash_is_refused_naming_the_entry() {
    for id in ["", "a/b", ".."] {
        let toml = format!("[game.\"{id}\".\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n");
        let refused = files("", &toml).expect_err(id);
        assert_eq!(refused.len(), 1, "{id}: {refused:?}");
        assert!(
            refused[0].contains(&format!("game `{id}` of `retroarch`")),
            "{id}: {refused:?}"
        );
        assert!(refused[0].contains("native id"), "{refused:?}");
    }
    let content = "[game.\"a/b\"]\nplace = [\"Flycast/x.cht\"]\n";
    assert!(files("", content).is_err());
}

#[test]
fn a_global_or_profile_scoped_entry_on_what_a_profile_owns_is_refused_and_a_per_game_one_wins() {
    let aspect = "[\"retroarch.cfg\"]\naspect_ratio_index = \"16_9\"\n";
    let refused = files(PROFILE, aspect).expect_err("refused");
    assert!(
        refused[0].contains("`retroarch.cfg › aspect_ratio_index` of `retroarch` is set globally and also written by display profile `default`"),
        "{refused:?}"
    );

    let scoped = format!(
        "{PROFILE}[profile.default.retroarch.\"retroarch.cfg\"]\naspect_ratio_index = \"core\"\n"
    );
    let refused = files(&scoped, "").expect_err("refused");
    assert!(
        refused[0].contains("written by display profile `default`"),
        "{refused:?}"
    );

    let per_game = "[game.\"Jet Set\".\"Flycast.cfg\"]\naspect_ratio_index = \"4_3\"\n";
    assert!(files(PROFILE, per_game).is_ok());
    // Another key of the same file is not owned.
    assert!(files(PROFILE, "[\"retroarch.cfg\"]\nvideo_driver = \"gl\"\n").is_ok());
}

#[test]
fn a_resolution_option_of_each_core_is_owned_by_a_profile_with_a_target() {
    let cores = [
        ("Beetle PSX HW", "beetle_psx_hw_internal_resolution"),
        ("SwanStation", "swanstation_GPU_ResolutionScale"),
        ("Flycast", "reicast_internal_resolution"),
        ("Mupen64Plus-Next", "mupen64plus-43screensize"),
        ("Mupen64Plus-Next", "mupen64plus-169screensize"),
        ("Mupen64Plus-Next", "mupen64plus-parallel-rdp-upscaling"),
        ("melonDS", "melonds_opengl_resolution"),
        ("melonDS DS", "melonds_opengl_resolution"),
    ];
    for (core, option) in cores {
        let toml = format!("[\"{core}.opt\"]\n{option} = \"2\"\n");
        let refused = files(PROFILE, &toml).expect_err(option);
        assert!(
            refused[0].contains(&format!("{core}.opt › {option}")),
            "{option}: {refused:?}"
        );
        let per_game = format!("[game.\"Jet Set\".\"{core}.opt\"]\n{option} = \"2\"\n");
        assert!(files(PROFILE, &per_game).is_ok(), "{core}");
        // Without a profile that has a target there is nothing to collide with.
        assert!(files("", &toml).is_ok(), "{core}");
    }
    // Another option of a core with a resolution option is not owned.
    assert!(files(PROFILE, "[\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n").is_ok());
}

#[test]
fn the_catalog_reports_the_aspect_and_the_resolution_options_a_profile_writes() {
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let intent = files(PROFILE, "").expect("loads");

    let keys = registry.semantic_keys("retroarch", SemanticEntry::Profile(&intent.profiles()[0]));

    let key = |file: &str, name: &str| NativeKey::new(file, None, name);
    assert!(keys.contains(&key("retroarch.cfg", "aspect_ratio_index")));
    for (file, name) in [
        ("Beetle PSX HW.opt", "beetle_psx_hw_internal_resolution"),
        ("SwanStation.opt", "swanstation_GPU_ResolutionScale"),
        ("Flycast.opt", "reicast_internal_resolution"),
        ("Mupen64Plus-Next.opt", "mupen64plus-43screensize"),
        ("Mupen64Plus-Next.opt", "mupen64plus-169screensize"),
        ("Mupen64Plus-Next.opt", "mupen64plus-parallel-rdp-upscaling"),
        ("melonDS.opt", "melonds_opengl_resolution"),
        ("melonDS DS.opt", "melonds_opengl_resolution"),
    ] {
        assert!(keys.contains(&key(file, name)), "{file} {name}");
    }
    assert_eq!(keys.len(), 9);

    let only_aspect = files("[profile.default]\naspect = \"display\"\n", "").expect("loads");
    assert_eq!(
        registry.semantic_keys(
            "retroarch",
            SemanticEntry::Profile(&only_aspect.profiles()[0])
        ),
        [key("retroarch.cfg", "aspect_ratio_index")]
    );
}
