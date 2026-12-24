//! `installed.toml`: what each promotion installed, read back as it was written, and a build from
//! before emukeep recorded as `unknown` with its hash.

use std::fs;

use emukeep_core::update::{Installed, InstalledBuild, Store};

fn promoted() -> InstalledBuild {
    InstalledBuild {
        version: "2.7".to_owned(),
        tag: Some("v2.7".to_owned()),
        sha256: Some("ab".repeat(32)),
        commit: None,
        source:
            "GitHub release v2.7 of cemu-project/Cemu, verified by the sha256 the release publishes"
                .to_owned(),
        date: "2026-12-24T10:00:00Z".to_owned(),
    }
}

#[test]
fn a_promotion_is_read_back_as_it_was_recorded() {
    let home = tempfile::tempdir().expect("home");
    let store = Store::at(home.path());
    let mut installed = Installed::read(&store).expect("no file is an empty record");
    assert_eq!(installed.get("cemu"), None);

    installed.set("cemu", promoted());
    installed.set(
        "eden",
        InstalledBuild {
            version: "unknown".to_owned(),
            tag: None,
            sha256: None,
            commit: Some("cd".repeat(32)),
            source: "Flathub commit \"quoted\" of app/dev.eden_emu.eden/x86_64/stable".to_owned(),
            date: "2026-12-24T10:01:00Z".to_owned(),
        },
    );
    installed.write(&store).expect("written");

    let again = Installed::read(&store).expect("read");
    assert_eq!(again.get("cemu"), Some(&promoted()));
    assert_eq!(again, installed);
    let text = fs::read_to_string(store.root().join("installed.toml")).expect("text");
    assert!(text.contains("[cemu]"), "{text}");
    assert!(text.contains("tag = \"v2.7\""), "{text}");
}

#[test]
fn a_build_is_told_by_its_version_and_by_its_tag_when_the_version_is_unknown() {
    let mut build = promoted();
    assert_eq!(build.label(), "2.7");
    build.version = "unknown".to_owned();
    assert_eq!(build.label(), "v2.7");
}

#[test]
fn a_build_from_before_emukeep_is_unknown_with_its_hash() {
    let build = InstalledBuild::unknown(Some("ef".repeat(32)), None, "2026-12-24T10:00:00Z");

    assert_eq!(build.version, "unknown");
    assert_eq!(build.sha256.as_deref(), Some("ef".repeat(32).as_str()));
    assert!(build.source.contains("before emukeep"), "{}", build.source);
}

#[test]
fn a_record_that_is_not_toml_is_an_error_and_not_an_empty_record() {
    let home = tempfile::tempdir().expect("home");
    let store = Store::at(home.path());
    fs::write(store.root().join("installed.toml"), "[cemu\nversion = ").expect("bad");

    let why = Installed::read(&store).expect_err("unreadable");

    assert!(why.contains("installed.toml"), "{why}");
}
