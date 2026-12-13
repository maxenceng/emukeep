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
        },
        own: vec![file],
        games: Vec::new(),
        expected: Vec::new(),
        content: Vec::new(),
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
