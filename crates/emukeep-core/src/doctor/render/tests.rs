use super::*;
use crate::doctor::{Check, Feature, Report, Status, Usage};

fn report(features: Vec<(Feature, Usage)>) -> Report {
    Report {
        intent_check: Check::new("intent dir", Status::Ready, "/intent"),
        intent: None,
        features,
    }
}

fn eden_missing() -> Check {
    Check::new("install of eden", Status::Missing, "no install was found")
        .fix("install eden")
        .of("eden")
}

#[test]
fn a_check_is_its_status_name_detail_messages_and_fix() {
    let mut check = Check::new("intent dir", Status::Missing, "/x does not load").fix("fix them");
    check.messages = vec!["a.toml:1: bad".to_owned()];

    assert_eq!(
        check_text(&check),
        "missing  intent dir: /x does not load\n\
         \x20        a.toml:1: bad\n\
         \x20        fix: fix them\n"
    );
}

#[test]
fn the_text_report_heads_with_the_intent_then_groups_checks_per_feature() {
    let report = report(vec![
        (
            Feature::Apply,
            Usage::Used(vec![
                Check::new("rpcs3 not running", Status::Warning, "rpcs3 is running"),
                eden_missing(),
            ]),
        ),
        (Feature::Update, Usage::NotUsed),
        (Feature::Import, Usage::NotKnown),
    ]);

    assert_eq!(
        text(&report),
        "intent\n\
         \x20 ready    intent dir: /intent\n\
         apply / prune\n\
         \x20 warning  rpcs3 not running: rpcs3 is running\n\
         \x20 missing  install of eden: no install was found\n\
         \x20          fix: install eden\n\
         check-update / update\n\
         \x20 not used\n\
         import\n\
         \x20 not checked: the intent did not load\n\
         \n\
         not ready: 1 check missing, 1 warning\n"
    );
}

#[test]
fn json_carries_a_schema_version_and_the_same_checks() {
    let report = report(vec![
        (Feature::Apply, Usage::Used(vec![eden_missing()])),
        (Feature::Update, Usage::NotUsed),
    ]);

    assert_eq!(
        json(&report),
        concat!(
            r#"{"schema_version":1,"ready":false,"#,
            r#""intent":{"name":"intent dir","target":null,"status":"ready","detail":"/intent","messages":[],"fix":null},"#,
            r#""features":["#,
            r#"{"feature":"apply","label":"apply / prune","usage":"used","checks":["#,
            r#"{"name":"install of eden","target":"eden","status":"missing","detail":"no install was found","messages":[],"fix":"install eden"}]},"#,
            r#"{"feature":"update","label":"check-update / update","usage":"not-used","checks":[]}]}"#,
            "\n"
        )
    );
}

#[test]
fn json_strings_are_escaped() {
    assert_eq!(string("a\"b\\c\nd\u{1}"), r#""a\"b\\c\nd\u0001""#);
}

#[test]
fn a_check_listed_under_several_features_counts_once() {
    let report = report(vec![
        (Feature::Apply, Usage::Used(vec![eden_missing()])),
        (Feature::Launch, Usage::Used(vec![eden_missing()])),
    ]);

    assert!(
        text(&report).ends_with("\nnot ready: 1 check missing\n"),
        "{}",
        text(&report)
    );
}
