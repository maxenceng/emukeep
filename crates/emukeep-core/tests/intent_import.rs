//! The `[import.watch]` table of `emukeep.toml`: the folder each system's downloads are read from.
//! Fixture dirs and a fake catalog only.

use emukeep_core::intent::{
    AdapterKind, IMPORT_SYSTEMS, Intent, NativeKey, Problem, SemanticEntry, TargetCatalog, load,
};

struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, _: &str) -> Option<AdapterKind> {
        None
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }
}

fn load_shared(text: &str) -> Result<Intent, Vec<Problem>> {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("emukeep.toml"), text).expect("write emukeep.toml");
    load(dir.path(), &FakeCatalog)
}

fn refused(text: &str) -> Vec<String> {
    load_shared(text)
        .expect_err("the intent is refused")
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn watched(intent: &Intent) -> Vec<(String, String)> {
    intent
        .watch_folders()
        .into_iter()
        .map(|watch| (watch.system, watch.folder))
        .collect()
}

#[test]
fn with_no_import_table_every_system_is_watched_under_downloads() {
    let intent = load_shared("").expect("loads");

    assert_eq!(
        watched(&intent),
        [
            ("switch".to_owned(), "~/Downloads/switch".to_owned()),
            ("ps3".to_owned(), "~/Downloads/ps3".to_owned()),
            ("ps4".to_owned(), "~/Downloads/ps4".to_owned()),
            ("wiiu".to_owned(), "~/Downloads/wiiu".to_owned()),
        ]
    );
    assert_eq!(IMPORT_SYSTEMS, ["switch", "ps3", "ps4", "wiiu"]);
}

#[test]
fn a_watch_table_names_exactly_the_folders_it_lists() {
    let intent = load_shared(
        "[import.watch]\nwiiu = \"/mnt/games/incoming/wiiu\"\nswitch = \"~/Inbox/switch\"\n",
    )
    .expect("loads");

    assert_eq!(
        watched(&intent),
        [
            ("switch".to_owned(), "~/Inbox/switch".to_owned()),
            ("wiiu".to_owned(), "/mnt/games/incoming/wiiu".to_owned()),
        ],
        "in the order of the systems, whatever the file's"
    );
}

#[test]
fn an_empty_watch_table_watches_nothing_and_an_import_table_without_one_keeps_the_defaults() {
    assert!(
        load_shared("[import.watch]\n")
            .expect("loads")
            .watch_folders()
            .is_empty()
    );
    assert_eq!(
        load_shared("[import]\n")
            .expect("loads")
            .watch_folders()
            .len(),
        4
    );
}

#[test]
fn an_unknown_system_is_refused_with_its_place() {
    let problems = refused("[import.watch]\nswitch = \"~/a\"\nxbox = \"~/b\"\n");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("emukeep.toml:3"), "{problems:?}");
    assert!(
        problems[0]
            .contains("`xbox` is no system `import` handles: expected switch, ps3, ps4 or wiiu"),
        "{problems:?}"
    );
}

#[test]
fn a_folder_that_is_not_a_string_is_refused_with_its_place() {
    let problems = refused("[import.watch]\nswitch = 3\nps3 = [\"~/a\"]\n");

    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("emukeep.toml:2"), "{problems:?}");
    assert!(problems[0].contains("must be a string"), "{problems:?}");
    assert!(problems[1].contains("emukeep.toml:3"), "{problems:?}");
}

#[test]
fn a_folder_that_is_neither_absolute_nor_under_the_home_is_refused() {
    let problems = refused("[import.watch]\nswitch = \"downloads/switch\"\nps3 = \"\"\n");

    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("start with / or ~/"), "{problems:?}");
    assert!(problems[1].contains("emukeep.toml:3"), "{problems:?}");
}

#[test]
fn an_unknown_key_in_the_import_table_is_refused() {
    let problems = refused("[import]\nwatchers = 1\n");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("unknown key `watchers` in [import]: expected watch, switch or tools"),
        "{problems:?}"
    );
}

#[test]
fn the_switch_and_tool_settings_default_to_keeping_only_the_newest_update_and_nsz_on_path() {
    let intent = load_shared("").expect("loads");

    assert!(!intent.keep_old_updates());
    assert_eq!(intent.nsz_path(), None);
}

#[test]
fn keep_old_updates_and_the_nsz_path_are_read_from_their_tables() {
    let intent = load_shared(
        "[import.switch]\nkeep_old_updates = true\n[import.tools]\nnsz = \"/opt/nsz/nsz\"\n",
    )
    .expect("loads");

    assert!(intent.keep_old_updates());
    assert_eq!(intent.nsz_path().as_deref(), Some("/opt/nsz/nsz"));
}

#[test]
fn an_nsz_path_under_the_home_is_kept_as_written() {
    let intent = load_shared("[import.tools]\nnsz = \"~/.local/bin/nsz\"\n").expect("loads");

    assert_eq!(intent.nsz_path().as_deref(), Some("~/.local/bin/nsz"));
}

#[test]
fn an_unknown_key_under_switch_or_tools_is_refused_with_its_place() {
    let problems = refused("[import.switch]\nkeep = true\n[import.tools]\nnsp = \"/a\"\n");

    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("emukeep.toml:2"), "{problems:?}");
    assert!(
        problems[0].contains("unknown key `keep` in [import.switch]: expected keep_old_updates"),
        "{problems:?}"
    );
    assert!(
        problems[1].contains("unknown key `nsp` in [import.tools]: expected nsz or ps4-pkg-tool"),
        "{problems:?}"
    );
}

#[test]
fn a_keep_old_updates_that_is_not_a_boolean_is_refused() {
    let problems = refused("[import.switch]\nkeep_old_updates = \"yes\"\n");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("must be true or false"),
        "{problems:?}"
    );
}

#[test]
fn a_relative_nsz_path_is_refused() {
    let problems = refused("[import.tools]\nnsz = \"bin/nsz\"\n");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("emukeep.toml:2"), "{problems:?}");
    assert!(
        problems[0].contains("must start with / or ~/"),
        "{problems:?}"
    );
}

#[test]
fn the_nsz_program_is_the_path_with_the_home_in_place_of_a_leading_tilde() {
    let home = std::path::Path::new("/h");
    let under_home = load_shared("[import.tools]\nnsz = \"~/bin/nsz\"\n").expect("loads");
    let absolute = load_shared("[import.tools]\nnsz = \"/opt/nsz\"\n").expect("loads");

    assert_eq!(under_home.nsz_program(home), Some("/h/bin/nsz".into()));
    assert_eq!(absolute.nsz_program(home), Some("/opt/nsz".into()));
    assert_eq!(load_shared("").expect("loads").nsz_program(home), None);
}

#[test]
fn the_ps4_pkg_tool_defaults_to_path_and_is_read_from_the_tools_table() {
    let home = std::path::Path::new("/h");
    let none = load_shared("").expect("loads");
    let under_home =
        load_shared("[import.tools]\nps4-pkg-tool = \"~/bin/ps4-pkg-tool\"\n").expect("loads");
    let absolute =
        load_shared("[import.tools]\nps4-pkg-tool = \"/opt/p/ps4-pkg-tool\"\n").expect("loads");

    assert_eq!(none.ps4_pkg_tool_program(home), None);
    assert_eq!(
        under_home.ps4_pkg_tool_program(home),
        Some("/h/bin/ps4-pkg-tool".into())
    );
    assert_eq!(
        absolute.ps4_pkg_tool_program(home),
        Some("/opt/p/ps4-pkg-tool".into())
    );
}

#[test]
fn a_relative_ps4_pkg_tool_path_is_refused_with_its_place() {
    let problems = refused("[import.tools]\nps4-pkg-tool = \"bin/tool\"\n");

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("emukeep.toml:2"), "{problems:?}");
    assert!(
        problems[0].contains("`ps4-pkg-tool` names `bin/tool`: a path must start with / or ~/"),
        "{problems:?}"
    );
}
