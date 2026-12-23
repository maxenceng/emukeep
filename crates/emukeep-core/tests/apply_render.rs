//! The apply report as a person reads it, and as `--json` writes it.

use std::path::PathBuf;

use emukeep_core::apply::{Change, Report, Status, TargetOutcome, json, text};

fn outcome(target: &str, status: Status, reason: Option<&str>) -> TargetOutcome {
    TargetOutcome {
        target: target.to_owned(),
        status,
        reason: reason.map(str::to_owned),
        warnings: Vec::new(),
        changes: Vec::new(),
    }
}

fn report(dry_run: bool) -> Report {
    let mut dolphin = outcome("dolphin", Status::Written, None);
    dolphin.warnings = vec!["dolphin not running: no process is declared".to_owned()];
    dolphin.changes = vec![
        Change::Keys {
            path: PathBuf::from("/h/GFX.ini"),
            keys: vec!["GFX.ini › Settings › ShowFPS".to_owned()],
        },
        Change::Placed {
            path: PathBuf::from("/h/GameSettings/GM4E01.ini"),
        },
        Change::Enabled {
            game: "GM4E01".to_owned(),
            name: "60 fps".to_owned(),
        },
    ];
    Report {
        dry_run,
        display: None,
        targets: vec![
            dolphin,
            outcome(
                "eden",
                Status::Skipped,
                Some("no install of `eden` was found"),
            ),
            outcome("pcsx2", Status::Unchanged, None),
            outcome("rpcs3", Status::Refused, Some("rpcs3 is running")),
            outcome("cemu", Status::Failed, Some("/h/x could not be saved")),
        ],
    }
}

#[test]
fn the_text_report_lists_each_target_with_its_outcome_reason_warnings_and_changes() {
    assert_eq!(
        text(&report(false)),
        "written    dolphin\n\
         \x20          warning: dolphin not running: no process is declared\n\
         \x20          /h/GFX.ini: GFX.ini › Settings › ShowFPS\n\
         \x20          placed /h/GameSettings/GM4E01.ini\n\
         \x20          enabled `60 fps` for game GM4E01\n\
         skipped    eden: no install of `eden` was found\n\
         unchanged  pcsx2\n\
         refused    rpcs3: rpcs3 is running\n\
         failed     cemu: /h/x could not be saved\n\
         \n\
         1 written, 1 unchanged, 1 skipped, 1 refused, 1 failed\n"
    );
}

#[test]
fn a_dry_run_says_what_would_be_written_and_that_nothing_was() {
    let said = text(&report(true));

    assert!(
        said.starts_with(
            "dry run, nothing is written\nwould write  dolphin\n             warning: dolphin not running"
        ),
        "{said}"
    );
    assert!(
        said.ends_with("\n1 would be written, 1 unchanged, 1 skipped, 1 refused, 1 failed\n"),
        "{said}"
    );
}

#[test]
fn json_carries_a_schema_version_the_outcome_of_each_target_and_whether_the_run_succeeded() {
    let one = Report {
        dry_run: true,
        display: None,
        targets: vec![
            TargetOutcome {
                warnings: vec!["n".to_owned()],
                changes: vec![
                    Change::Keys {
                        path: PathBuf::from("/h/a.ini"),
                        keys: vec!["k".to_owned()],
                    },
                    Change::Placed {
                        path: PathBuf::from("/h/p"),
                    },
                    Change::Enabled {
                        game: "G".to_owned(),
                        name: "x\"y".to_owned(),
                    },
                ],
                ..outcome("dolphin", Status::Written, None)
            },
            outcome("eden", Status::Skipped, Some("no install")),
        ],
    };

    assert_eq!(
        json(&one),
        concat!(
            r#"{"schema_version":1,"dry_run":true,"succeeded":true,"display":null,"targets":["#,
            r#"{"target":"dolphin","status":"written","reason":null,"warnings":["n"],"changes":["#,
            r#"{"kind":"keys","path":"/h/a.ini","keys":["k"]},"#,
            r#"{"kind":"placed","path":"/h/p"},"#,
            r#"{"kind":"enabled","game":"G","name":"x\"y"}]},"#,
            r#"{"target":"eden","status":"skipped","reason":"no install","warnings":[],"changes":[]}]}"#,
            "\n"
        )
    );
    assert!(json(&report(false)).contains(r#""succeeded":false"#));
}

#[test]
fn the_profile_written_and_why_it_matched_are_in_the_text_and_in_json() {
    let report = Report {
        display: Some(emukeep_core::apply::MatchedProfile {
            profile: "tv".to_owned(),
            why: "the output is 3840x2160".to_owned(),
        }),
        ..report(false)
    };

    assert!(
        text(&report).contains("display profile `tv`: the output is 3840x2160\n"),
        "{}",
        text(&report)
    );
    assert!(
        json(&report).contains(r#""display":{"profile":"tv","why":"the output is 3840x2160"}"#),
        "{}",
        json(&report)
    );
}
