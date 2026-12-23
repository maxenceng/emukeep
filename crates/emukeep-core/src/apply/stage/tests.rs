use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::adapters::InstallKind;
use crate::adapters::codec::{self, Format};

/// An install that stages `/x/a.ini` as `text`.
fn writing(text: &str) -> StagedInstall {
    let file = OpenFile {
        path: PathBuf::from("/x/a.ini"),
        original: String::new(),
        codec: codec::open(Format::Ini, "a.ini", text).expect("an INI file"),
    };
    StagedInstall {
        install: Install {
            kind: InstallKind::Native,
            version: None,
            files: BTreeMap::new(),
            start: None,
        },
        touched: vec![file.path.clone()],
        own: vec![file],
        games: Vec::new(),
        expected: Vec::new(),
        global_folders: Vec::new(),
        content: Vec::new(),
        layout_files: Vec::new(),
    }
}

#[test]
fn two_installs_that_save_different_text_to_one_file_are_refused() {
    let installs = [writing("[S]\nk = 1\n"), writing("[S]\nk = 2\n")];

    let refused = shared_files(&installs).expect_err("two versions of one file");

    assert!(refused.contains("/x/a.ini"), "{refused}");
}

#[test]
fn two_installs_that_save_the_same_text_to_one_file_are_fine() {
    let installs = [writing("[S]\nk = 1\n"), writing("[S]\nk = 1\n")];

    assert_eq!(shared_files(&installs), Ok(()));
}

/// An install that needs `/x/a.ini` as it already is on disk.
fn keeping() -> StagedInstall {
    StagedInstall {
        own: Vec::new(),
        ..writing("")
    }
}

#[test]
fn an_install_that_keeps_a_shared_file_as_it_is_refuses_one_that_changes_it() {
    for installs in [
        [writing("[S]\nk = 1\n"), keeping()],
        [keeping(), writing("[S]\nk = 1\n")],
    ] {
        let refused = shared_files(&installs).expect_err("one changes what the other keeps");

        assert!(refused.contains("/x/a.ini"), "{refused}");
    }
}

#[test]
fn two_installs_that_both_keep_a_shared_file_are_fine() {
    assert_eq!(shared_files(&[keeping(), keeping()]), Ok(()));
}
