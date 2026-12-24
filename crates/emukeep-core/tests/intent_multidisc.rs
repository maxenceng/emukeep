//! The `[multidisc.groups.<system>]` tables of `emukeep.toml`: discs the user lists as one game,
//! which `merge-discs` merges in the order listed.

use emukeep_core::intent::{
    AdapterKind, Intent, NativeKey, Problem, SemanticEntry, TargetCatalog, load,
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

#[test]
fn a_group_lists_its_discs_in_order_under_its_system() {
    let intent = load_shared(
        "[multidisc.groups.psx]\n\"Armored Core - Nexus\" = [\"AC (Disc 1) (Evolution).chd\", \"AC (Disc 2) (Revolution).chd\"]\n[multidisc.groups.saturn]\n\"Other\" = [\"b.cue\", \"a.cue\"]\n",
    )
    .expect("loads");

    let psx = intent.disc_groups("psx");
    assert_eq!(psx.len(), 1);
    assert_eq!(psx[0].name, "Armored Core - Nexus");
    assert_eq!(
        psx[0].discs,
        [
            "AC (Disc 1) (Evolution).chd",
            "AC (Disc 2) (Revolution).chd"
        ]
    );
    assert_eq!(intent.disc_groups("saturn")[0].discs, ["b.cue", "a.cue"]);
    assert!(intent.disc_groups("3do").is_empty());
}

#[test]
fn a_file_in_two_groups_of_a_system_is_refused_naming_both() {
    let problems = refused(
        "[multidisc.groups.psx]\n\"A\" = [\"x.chd\", \"y.chd\"]\n\"B\" = [\"y.chd\", \"z.chd\"]\n",
    );

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("`y.chd` is listed in two groups of psx"),
        "{problems:?}"
    );
    assert!(problems[0].contains("emukeep.toml:3"), "{problems:?}");
    assert!(
        problems[0].contains("also at emukeep.toml:2"),
        "{problems:?}"
    );
}

#[test]
fn the_same_file_in_groups_of_two_systems_is_fine() {
    load_shared(
        "[multidisc.groups.psx]\n\"A\" = [\"x.chd\", \"y.chd\"]\n[multidisc.groups.saturn]\n\"A\" = [\"x.chd\", \"y.chd\"]\n",
    )
    .expect("loads");
}

#[test]
fn a_group_needs_two_distinct_plain_file_names() {
    for (body, expected) in [
        (
            "\"A\" = [\"x.chd\"]",
            "lists one disc: a set has at least two",
        ),
        ("\"A\" = [\"x.chd\", \"x.chd\"]", "lists `x.chd` twice"),
        ("\"A\" = [\"d/x.chd\", \"y.chd\"]", "is not a file name"),
        ("\"A\" = \"x.chd\"", "must be a list of file names"),
        ("\"A/B\" = [\"x.chd\", \"y.chd\"]", "is not a folder name"),
        ("\"A\" = [1, \"y.chd\"]", "must be a string"),
    ] {
        let problems = refused(&format!("[multidisc.groups.psx]\n{body}\n"));
        assert!(
            problems.iter().any(|p| p.contains(expected)),
            "{body}: {problems:?}"
        );
    }
}

#[test]
fn unknown_keys_of_multidisc_are_refused() {
    let problems = refused("[multidisc]\nmerge = true\n");
    assert!(
        problems[0].contains("unknown key `merge` in [multidisc]: expected groups"),
        "{problems:?}"
    );
}
