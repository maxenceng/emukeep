use super::*;
use crate::intent::{NativeEntry, NativeKey, Place, Scope, Setting, Value};
use crate::json_read::parse;

fn judged(key: &str, class: Class) -> Judged {
    Judged {
        entry: NativeEntry {
            target: "eden".to_owned(),
            scope: Scope::Global,
            key: NativeKey::new("qt-config.ini", Some("UI"), key),
            setting: Setting::Set(Value::Integer(3)),
            at: Place {
                file: "emulators/eden.toml".into(),
                line: 4,
            },
        },
        game: None,
        class,
    }
}

fn report(entries: Vec<Judged>) -> Report {
    Report::judged(
        "eden",
        Builds::new("0.2.1", "0.2.2", "build /tmp/eden.AppImage"),
        entries,
    )
}

#[test]
fn every_entry_kept_is_intact_and_exits_zero_whatever_keys_the_candidate_added() {
    let mut report = report(vec![
        judged("fps", Class::Kept),
        judged("scale", Class::Kept),
    ]);
    report.added.push(Added {
        file: "qt-config.ini".to_owned(),
        key: NativeKey::new("", Some("UI"), "new_toggle"),
    });

    assert_eq!(report.verdict, Verdict::Intact);
    assert_eq!(report.exit_code(), 0);
}

#[test]
fn one_entry_that_is_not_kept_makes_the_intent_affected_and_exits_one() {
    for class in [
        Class::Renamed { to: "x".into() },
        Class::Dropped,
        Class::Reset { now: None },
        Class::MeaningChanged {
            was: "a".into(),
            now: None,
        },
    ] {
        let report = report(vec![judged("fps", Class::Kept), judged("scale", class)]);

        assert_eq!(report.verdict, Verdict::Affected);
        assert_eq!(report.exit_code(), 1);
    }
}

#[test]
fn inconclusive_exits_two_and_refused_exits_three_each_naming_why() {
    let inconclusive =
        Report::inconclusive("eden", "the probe timed out after 120 s and was killed");
    let refused = Report::refused("eden", "the candidate is older than the install");

    assert_eq!(inconclusive.exit_code(), 2);
    assert_eq!(refused.exit_code(), 3);
    assert!(
        inconclusive
            .text()
            .contains("inconclusive: the probe timed out after 120 s and was killed")
    );
    assert!(
        refused
            .text()
            .contains("refused: the candidate is older than the install")
    );
}

#[test]
fn the_text_names_each_class_with_the_key_and_what_to_do_about_it() {
    let text = report(vec![
        judged("fps", Class::Kept),
        judged("old", Class::Renamed { to: "new".into() }),
        judged("gone", Class::Dropped),
        judged(
            "scale",
            Class::Reset {
                now: Some(Value::Integer(6)),
            },
        ),
        judged(
            "backend",
            Class::MeaningChanged {
                was: "high".into(),
                now: Some("mid".into()),
            },
        ),
    ])
    .text();

    assert!(text.contains("affected"), "{text}");
    assert!(text.contains("kept"), "{text}");
    assert!(text.contains("renamed") && text.contains("`new`"), "{text}");
    assert!(
        text.contains("dropped") && text.contains("qt-config.ini › UI › gone"),
        "{text}"
    );
    assert!(text.contains("reset") && text.contains("now 6"), "{text}");
    assert!(text.contains("`high`") && text.contains("`mid`"), "{text}");
    assert!(text.contains("emulators/eden.toml:4"), "{text}");
}

#[test]
fn added_keys_are_listed_for_information_apart_from_the_entries() {
    let mut report = report(vec![judged("fps", Class::Kept)]);
    report.added.push(Added {
        file: "qt-config.ini".to_owned(),
        key: NativeKey::new("", Some("UI"), "new_toggle"),
    });

    let text = report.text();

    assert!(text.contains("keys the candidate added"), "{text}");
    assert!(text.contains("new_toggle"), "{text}");
}

#[test]
fn the_text_says_how_the_candidate_was_verified_when_it_was_fetched() {
    let mut report = report(vec![judged("fps", Class::Kept)]);
    report.builds.source =
        "fetched from Forgejo (canary 1.4.15), checked by size only: Ryubing publishes no digest"
            .to_owned();

    assert!(report.text().contains("checked by size only"));
}

#[test]
fn the_json_is_valid_and_carries_the_verdict_the_exit_code_and_each_entry() {
    let report = report(vec![
        judged("fps", Class::Kept),
        judged("old", Class::Renamed { to: "new".into() }),
    ]);

    let json = parse(&report.json()).expect("valid JSON");

    assert_eq!(json.get("schema_version").and_then(|v| v.as_i64()), Some(1));
    assert_eq!(json.get("target").and_then(|v| v.as_str()), Some("eden"));
    assert_eq!(
        json.get("verdict").and_then(|v| v.as_str()),
        Some("affected")
    );
    assert_eq!(json.get("exit_code").and_then(|v| v.as_i64()), Some(1));
    let entries = json
        .get("entries")
        .and_then(|v| v.as_array())
        .expect("entries");
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[1].get("class").and_then(|v| v.as_str()),
        Some("renamed")
    );
    assert_eq!(entries[1].get("hint").and_then(|v| v.as_str()), Some("new"));
}

#[test]
fn a_refusal_in_json_names_its_reason() {
    let json = parse(&Report::refused("eden", "no gamescope").json()).expect("valid JSON");

    assert_eq!(
        json.get("verdict").and_then(|v| v.as_str()),
        Some("refused")
    );
    assert_eq!(
        json.get("reason").and_then(|v| v.as_str()),
        Some("no gamescope")
    );
    assert_eq!(json.get("exit_code").and_then(|v| v.as_i64()), Some(3));
}

const INSTALLED: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";
const CANDIDATE: &str = "27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67";

fn flathub_report() -> Report {
    Report::judged(
        "dolphin",
        Builds::new(
            "2609b",
            "2609b",
            "Flathub commit of org.DolphinEmu.dolphin-emu",
        )
        .commits(INSTALLED, CANDIDATE),
        vec![judged("fps", Class::Kept)],
    )
}

#[test]
fn the_text_names_both_commits_beside_the_versions() {
    let text = flathub_report().text();

    assert!(
        text.contains("installed 2609b (commit d9d4e09), candidate 2609b (commit 27b6ccc)"),
        "{text}"
    );
}

#[test]
fn the_json_carries_both_commits_in_full_and_null_for_a_build_that_has_none() {
    let json = parse(&flathub_report().json()).expect("valid json");

    assert_eq!(
        json.get("installed_commit").and_then(|v| v.as_str()),
        Some(INSTALLED)
    );
    assert_eq!(
        json.get("candidate_commit").and_then(|v| v.as_str()),
        Some(CANDIDATE)
    );
    let plain = parse(&report(vec![judged("fps", Class::Kept)]).json()).expect("valid json");
    assert!(
        plain
            .get("candidate_commit")
            .is_some_and(|v| v.as_str().is_none())
    );
}
