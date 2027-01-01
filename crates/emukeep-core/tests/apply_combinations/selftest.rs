//! That the checks here can fail: each is shown a deliberate violation.

use std::collections::BTreeMap;

use crate::check::{self, Case, Run};
use crate::known::{Known, verdict};
use crate::model::{Tag, Target};
use crate::{complete, state, targets};

fn table(name: &str) -> Target {
    targets::all()
        .into_iter()
        .find(|target| target.name == name)
        .expect("a table")
}

#[test]
fn a_target_with_no_table_is_named() {
    let mut tables = targets::all();
    tables.retain(|table| !["cemu", "ppsspp"].contains(&table.name));
    assert_eq!(
        complete::missing_targets(&tables),
        ["no table for `cemu`", "no table for `ppsspp`"]
    );
}

#[test]
fn a_supported_kind_with_no_case_is_named() {
    for (name, tag) in [
        ("eden", Tag::Hotkeys),
        ("cemu", Tag::Place),
        ("rpcs3", Tag::GamePlace),
        ("retroarch", Tag::GameLayout),
    ] {
        let mut table = table(name);
        table.kinds.retain(|kind| !kind.tags.contains(&tag));
        assert_eq!(
            complete::missing_kinds(&table),
            [format!("`{name}` supports {tag:?} and has no case for it")]
        );
    }
}

#[test]
fn a_rendered_system_with_no_layout_is_named() {
    let mut table = table("dolphin");
    for kind in &mut table.kinds {
        kind.lines.retain(|line| line.table != "layout.wii");
    }
    assert_eq!(
        complete::missing_systems(&table),
        ["`dolphin` renders `wii` and has no layout of it"]
    );
}

fn run_of(problems: &[&str]) -> Run {
    let case = Case {
        pads: 1,
        from: None,
        to: vec!["layout"],
        forbidden: None,
    };
    Run {
        cases: BTreeMap::from([(case, problems.iter().map(|p| (*p).to_owned()).collect())]),
        applies: 1,
    }
}

const LISTED: Known = Known {
    target: "eden",
    symptom: "the key is wrong",
    shows_in: |case| case.to.contains(&"layout"),
    says: "key is wrong",
};

#[test]
fn a_listed_failure_is_accepted() {
    let found = verdict("eden", &run_of(&["the key is wrong"]), &[LISTED]);
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_listed_case_that_passes_fails() {
    let found = verdict("eden", &run_of(&[]), &[LISTED]);
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("listed and passes"), "{found:?}");
}

#[test]
fn an_unlisted_failure_fails_even_in_a_listed_case() {
    for known in [&[LISTED][..], &[]] {
        let found = verdict(
            "eden",
            &run_of(&["the key is wrong", "a file is lost"]),
            known,
        );
        assert!(
            found.iter().any(|line| line.contains("a file is lost")),
            "{found:?}"
        );
    }
}

#[test]
fn an_entry_that_matches_no_case_fails() {
    let entry = Known {
        shows_in: |_| false,
        ..LISTED
    };
    let found = verdict("eden", &run_of(&[]), &[entry]);
    assert_eq!(found, ["listed and no case: the key is wrong"]);
}

#[test]
fn a_change_no_kind_owns_and_a_wrong_value_are_found() {
    let mut table = table("primehack");
    table.kinds[0].owns.clear();
    table.probes[0].want = Some(vec!["not this".to_owned()]);
    let problems: Vec<String> = check::run(&table).cases.into_values().flatten().collect();
    for says in ["a stray change to", "not Some([\"not this\"])"] {
        assert!(
            problems.iter().any(|problem| problem.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

#[test]
fn a_glob_takes_any_text_for_a_star() {
    for (pattern, text, matches) in [
        ("a/*/c", "a/b/c", true),
        ("a/*", "a/", true),
        ("*", "", true),
        ("a/*/c", "a/b/d", false),
        ("a", "ab", false),
    ] {
        assert_eq!(check::matches(pattern, text), matches, "{pattern} {text}");
    }
}

#[test]
fn a_lost_comment_and_a_stray_file_show_in_a_difference() {
    let before = state::Snapshot::from([("a.ini".to_owned(), b"[S]\n; kept\nk = 1\n".to_vec())]);
    let after = state::Snapshot::from([
        ("a.ini".to_owned(), b"[S]\nk = 1\n".to_vec()),
        ("new.ini".to_owned(), Vec::new()),
    ]);
    let changed: Vec<_> = state::diff(&state::read(&before), &state::read(&after))
        .into_keys()
        .collect();
    assert_eq!(
        changed,
        [
            ("a.ini".to_owned(), "S/#".to_owned()),
            ("new.ini".to_owned(), String::new()),
        ]
    );
}
