//! The real polkit probe, against scripts that stand in for `pkcheck`: what it is run with, and
//! that a missing program is the error of the probe.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::update::{PolkitAnswer, polkit_context};

/// An executable script; commands inside it are called by absolute path.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    emukeep_testkit::write_executable(&path, format!("#!/bin/sh\n{body}\n"));
    path
}

#[test]
fn polkit_says_whether_a_system_flatpak_update_needs_no_prompt_here() {
    let dir = tempfile::tempdir().expect("dir");
    let log = dir.path().join("log");
    let yes = script(
        dir.path(),
        "pkcheck-yes",
        &format!("printf '%s' \"$*\" > {}; exit 0", log.display()),
    );
    let challenge = script(
        dir.path(),
        "pkcheck-challenge",
        "echo 'polkit\\56challenge=true'; exit 2",
    );
    let no = script(dir.path(), "pkcheck-no", "exit 1");

    assert_eq!(polkit_context(&yes), Ok(PolkitAnswer::Authorised));
    let asked = fs::read_to_string(&log).expect("ran");
    assert!(
        asked.starts_with("--action-id org.freedesktop.Flatpak.app-update --process "),
        "{asked}"
    );
    assert!(
        asked.ends_with(&std::process::id().to_string()),
        "the process asked about is this one: {asked}"
    );
    assert_eq!(polkit_context(&challenge), Ok(PolkitAnswer::NeedsPassword));
    assert_eq!(polkit_context(&no), Ok(PolkitAnswer::Refused));
    let missing = polkit_context(Path::new("/nonexistent/pkcheck")).expect_err("no pkcheck");
    assert!(missing.contains("cannot be run"), "{missing}");
}
