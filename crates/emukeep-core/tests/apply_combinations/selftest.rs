use std::collections::BTreeMap;

use crate::check::{Case, Run, workers};
use crate::judge::{self, Step};
use crate::known::{Known, verdict};
use crate::model::{Tag, Target};
use crate::state::Snapshot;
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

fn snapshot(files: &[(&str, &str)]) -> Snapshot {
    files
        .iter()
        .map(|(name, text)| ((*name).to_owned(), state::shared(text.as_bytes())))
        .collect()
}

fn removal(untouched: &str, held: &str, after: &str) -> Vec<String> {
    let table = table("ryubing");
    let set = |names: &[&str]| {
        table.closure(
            names
                .iter()
                .fold(0, |set, name| set | 1 << table.index(name)),
        )
    };
    let game =
        |text: &str| snapshot(&[(".config/Ryujinx/games/01007300020fa000/Config.json", text)]);
    let [untouched, held, after] = [untouched, held, after].map(game);
    let step = Step {
        from: set(&["game layout", "game native"]),
        to: set(&["layout", "game native"]),
        pads: 1,
        before: &state::read(&untouched),
        held: &held,
        wanted: &untouched,
        after: &after,
    };
    let mut problems = Vec::new();
    judge::judge_step(&table, &step, &mut problems);
    problems
}

#[test]
fn a_removed_kind_that_undoes_its_lines_may_not_leave_them() {
    let table = table("eden");
    let with = table.closure(1 << table.index("game layout"));
    let game = |text: &str| snapshot(&[(".config/eden/custom/01007300020FA000.ini", text)]);
    let [untouched, held] = ["[Controls]\n", "[Controls]\nplayer_0_button_a=1\n"].map(game);
    let left = |after: &Snapshot| {
        let step = Step {
            from: with,
            to: table.closure(1 << table.index("layout")),
            pads: 1,
            before: &state::read(&untouched),
            held: &held,
            wanted: &untouched,
            after,
        };
        let mut problems = Vec::new();
        judge::judge_step(&table, &step, &mut problems);
        problems.len()
    };

    assert_eq!([left(&untouched), left(&held)], [0, 1]);
}

#[test]
fn a_removed_setting_that_loses_its_value_is_found() {
    let (untouched, held) = (r#"{"stick": 1}"#, r#"{"stick": 2}"#);
    assert_eq!(removal(untouched, held, held), Vec::<String>::new());
    let found = removal(untouched, held, untouched);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("/stick is Some([\"1\"]): it held"),
        "{found:?}"
    );
}

#[test]
fn a_kind_that_stays_may_write_its_value_back() {
    let untouched = r#"{"use_input_global_config": true}"#;
    let held = r#"{"use_input_global_config": false}"#;
    assert_eq!(removal(untouched, held, untouched), Vec::<String>::new());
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
    table.expected[0].want = Some(vec!["not this".to_owned()]);
    let problems: Vec<String> = crate::check::run(&table)
        .cases
        .into_values()
        .flatten()
        .collect();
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
        assert_eq!(judge::matches(pattern, text), matches, "{pattern} {text}");
    }
}

#[test]
fn a_lost_comment_and_a_stray_file_show_in_a_difference() {
    let before = snapshot(&[("a.ini", "[S]\n; kept\nk = 1\n")]);
    let after = snapshot(&[("a.ini", "[S]\nk = 1\n"), ("new.ini", "")]);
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

#[test]
fn a_kind_that_owns_a_whole_file_may_not_change_how_its_lines_end() {
    let mut table = table("primehack");
    let file = "folder/a.ini";
    table.kinds[0].owns = vec![(file.to_owned(), "*".to_owned())];
    table.expected.clear();
    let judged = |before: &str, after: &str| {
        let [before, after] = [before, after].map(|text| state::read(&snapshot(&[(file, text)])));
        let added = state::diff(&before, &after);
        let increments = judge::Increments::from([((0, 1), Some(added))]);
        let mut problems = Vec::new();
        judge::judge_fresh(&table, (1, 1), &before, &after, &increments, &mut problems);
        problems
    };

    assert!(judged("k = 1\r\n", "k = 2\r\n").is_empty());
    for after in ["k = 1\n", "k = 1\r\nl = 1\n", "\u{feff}k = 1\r\n"] {
        let problems = judged("k = 1\r\n", after);
        assert!(
            problems.iter().any(|found| found.contains("the line ends")),
            "{after:?}: {problems:?}"
        );
    }
}

#[test]
fn a_line_missing_from_a_list_is_found() {
    let wanted = targets::listed(&[], "a.ini", "S/#", "$Fly");
    let lines = |lines: &[&str]| lines.iter().map(ToString::to_string).collect::<Vec<_>>();

    assert!(wanted.holds(Some(&lines(&["$Run", "$Fly"]))));
    assert!(!wanted.holds(Some(&lines(&["$Run"]))));
    assert!(!wanted.holds(None));
}

#[test]
fn a_restored_home_has_none_of_the_folders_an_apply_made() {
    let home = tempfile::tempdir().expect("temp dir");
    targets::put(home.path(), "kept/a.txt", "a");
    let before = state::snapshot(home.path(), &Snapshot::new());
    targets::put(home.path(), "kept/new/deep/b.txt", "b");
    let after = state::snapshot(home.path(), &before);

    state::restore(home.path(), &after, &before);

    assert!(!home.path().join("kept/new").exists());
    assert!(home.path().join("kept/a.txt").exists());
}

#[test]
fn the_workers_are_as_many_as_the_tests_may_use() {
    assert_eq!(workers(Some("2"), 16), 2);
    for unusable in [None, Some("0"), Some("-1"), Some("many"), Some("")] {
        assert_eq!(workers(unusable, 16), 16, "{unusable:?}");
    }
}
