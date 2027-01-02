use std::fs;
use std::io;
use std::path::Path;

use super::*;

struct Named;

impl Updates for Named {
    fn is_update_name(&self, _: &Path, _: &str) -> bool {
        true
    }

    fn title_named(&self, _: &Path, _: &str) -> Option<String> {
        None
    }

    fn read(&self, update: &Path) -> Result<Identity, String> {
        let number: u64 = fs::read_to_string(update.join("version"))
            .map_err(|err| err.to_string())?
            .parse()
            .map_err(|_| "not a number".to_owned())?;
        Ok(Identity {
            title: "t".to_owned(),
            version: Ok(Version::new(vec![number], format!("v{number}"))),
        })
    }
}

fn staged_cannot_move(from: &Path, to: &Path) -> io::Result<()> {
    if from.to_string_lossy().ends_with(".emukeep-new") {
        return Err(io::Error::other("refused"));
    }
    fs::rename(from, to)
}

fn update(folder: &Path, version: u64) {
    fs::create_dir(folder).expect("dir");
    fs::write(folder.join("version"), version.to_string()).expect("version");
}

fn version_at(folder: &Path) -> String {
    fs::read_to_string(folder.join("version")).unwrap_or_default()
}

fn finished_with(folder: &Path, rename: Rename) -> Vec<Recovered> {
    let mut found = Vec::new();
    for swap in swaps_in(folder, &Named).expect("listed") {
        let judged = Judged::of(&swap, &Named);
        finish(swap, judged, rename, &mut found);
    }
    found
}

fn old_is_back_and_the_reason_said(dir: &Path, found: &[Recovered]) {
    assert_eq!(version_at(&dir.join("t")), "1", "{found:?}");
    assert_eq!(version_at(&dir.join(".t.emukeep-new")), "2");
    assert!(
        matches!(found, [Recovered::Warning(why)] if why.contains("refused")),
        "{found:?}"
    );
}

#[test]
fn a_staged_update_that_cannot_be_put_in_place_gets_the_set_aside_one_put_back() {
    let dir = tempfile::tempdir().expect("dir");
    update(&dir.path().join("t (replaced v1)"), 1);
    update(&dir.path().join(".t.emukeep-new"), 2);

    let found = finished_with(dir.path(), staged_cannot_move);

    old_is_back_and_the_reason_said(dir.path(), &found);
}

#[test]
fn a_staged_update_that_cannot_replace_the_installed_one_leaves_it_installed() {
    let dir = tempfile::tempdir().expect("dir");
    update(&dir.path().join("t"), 1);
    update(&dir.path().join(".t.emukeep-new"), 2);

    let found = finished_with(dir.path(), staged_cannot_move);

    old_is_back_and_the_reason_said(dir.path(), &found);
    assert!(!dir.path().join("t (replaced v1)").exists());
}
