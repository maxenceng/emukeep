use std::fs;
use std::io;

use emukeep_core::adapters::{Adapter, AdapterError, ProcessList, RunState};
use emukeep_core::intent::{NativeKey, Value};

use super::homes::{Home, apply, changed_lines, set, unset};

#[derive(Default)]
pub struct FakeProcesses {
    pub names: Vec<&'static str>,
    pub flatpak: Vec<&'static str>,
}

impl ProcessList for FakeProcesses {
    fn process_names(&self) -> io::Result<Vec<String>> {
        Ok(self.names.iter().map(|n| (*n).to_owned()).collect())
    }

    fn flatpak_apps(&self) -> io::Result<Vec<String>> {
        Ok(self.flatpak.iter().map(|n| (*n).to_owned()).collect())
    }

    fn executables(&self) -> io::Result<Vec<std::path::PathBuf>> {
        Ok(Vec::new())
    }
}

pub struct Case {
    pub target: &'static str,
    pub file: &'static str,
    pub relative_path: &'static str,
    pub change: (NativeKey, Value),
    pub add: (NativeKey, Value),
    pub remove: NativeKey,
    pub absent: NativeKey,
    pub running: FakeProcesses,
    pub idle: FakeProcesses,
}

pub fn run(fixture: &str, case: &Case, adapter: impl Fn(&Home) -> Box<dyn Adapter>) {
    let fresh = || {
        let home = Home::from_fixture(fixture);
        let adapter = adapter(&home);
        (home, adapter)
    };
    no_entries_leave_the_file_untouched(case, fresh());
    a_set_changes_only_its_key(case, fresh());
    a_set_of_the_held_value_changes_nothing(case, fresh());
    a_new_key_is_added_and_nothing_else_changes(case, fresh());
    an_unset_removes_only_its_key(case, fresh());
    an_unset_of_an_absent_key_changes_nothing(case, fresh());
    a_missing_file_is_not_found_and_nothing_is_written(case, fresh());
    the_running_check_tells_running_from_not_running(case, fresh().1.as_ref());
}

type Fresh = (Home, Box<dyn Adapter>);

fn value_of(adapter: &dyn Adapter, case: &Case, key: &NativeKey) -> Option<Value> {
    let install = &adapter.installs()[0];
    let file = adapter.open(install, case.file).expect("open the file");
    file.codec.get(key).expect("read the key")
}

fn no_entries_leave_the_file_untouched(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    let applied = apply(adapter.as_ref(), &[]).expect("applied");
    assert!(applied.is_empty(), "{}: wrote with no entries", case.target);
    assert_eq!(home.read(case.relative_path), before, "{}", case.target);
}

fn a_set_changes_only_its_key(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    let (key, value) = &case.change;
    apply(adapter.as_ref(), &[set(case.target, key, value.clone())]).expect("applied");

    let (removed, added) = changed_lines(&before, &home.read(case.relative_path));
    assert_eq!(
        (removed.len(), added.len()),
        (1, 1),
        "{}: a set changed {removed:?} into {added:?}",
        case.target
    );
    assert_eq!(value_of(adapter.as_ref(), case, key).as_ref(), Some(value));
}

fn a_set_of_the_held_value_changes_nothing(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    let (key, _) = &case.change;
    let held = value_of(adapter.as_ref(), case, key).expect("the file holds the key");
    let applied = apply(adapter.as_ref(), &[set(case.target, key, held)]).expect("applied");
    assert!(applied.is_empty(), "{}: rewrote a held value", case.target);
    assert_eq!(home.read(case.relative_path), before, "{}", case.target);
}

fn a_new_key_is_added_and_nothing_else_changes(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    let (key, value) = &case.add;
    assert_eq!(
        value_of(adapter.as_ref(), case, key),
        None,
        "{}: the key is there",
        case.target
    );
    apply(adapter.as_ref(), &[set(case.target, key, value.clone())]).expect("applied");

    let (removed, added) = changed_lines(&before, &home.read(case.relative_path));
    assert!(
        removed.is_empty()
            || (removed.len() == 1 && added.iter().any(|a| a.starts_with(&removed[0]))),
        "{}: adding a key changed {removed:?} into {added:?}",
        case.target
    );
    assert!(!added.is_empty(), "{}", case.target);
    assert_eq!(value_of(adapter.as_ref(), case, key).as_ref(), Some(value));
}

fn an_unset_removes_only_its_key(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    assert!(
        value_of(adapter.as_ref(), case, &case.remove).is_some(),
        "{}",
        case.target
    );
    apply(adapter.as_ref(), &[unset(case.target, &case.remove)]).expect("applied");

    let (removed, added) = changed_lines(&before, &home.read(case.relative_path));
    assert_eq!(
        (removed.len(), added.len()),
        (1, 0),
        "{}: an unset changed {removed:?} into {added:?}",
        case.target
    );
    assert_eq!(value_of(adapter.as_ref(), case, &case.remove), None);
}

fn an_unset_of_an_absent_key_changes_nothing(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    let applied = apply(adapter.as_ref(), &[unset(case.target, &case.absent)]).expect("applied");
    assert!(applied.is_empty(), "{}", case.target);
    assert_eq!(home.read(case.relative_path), before, "{}", case.target);
}

fn a_missing_file_is_not_found_and_nothing_is_written(case: &Case, (home, adapter): Fresh) {
    let path = home.path().join(case.relative_path);
    fs::remove_file(&path).expect("remove the file");
    if adapter.installs().is_empty() {
        assert!(!path.exists(), "{}: a file was created", case.target);
        return;
    }
    let (key, value) = &case.change;

    let err = apply(adapter.as_ref(), &[set(case.target, key, value.clone())])
        .expect_err("the file is missing");

    assert!(
        matches!(&err, AdapterError::NotFound { path: found, .. } if *found == path),
        "{}: {err:?}",
        case.target
    );
    assert!(
        err.to_string().contains(&path.display().to_string()),
        "{err}"
    );
    assert!(!path.exists(), "{}: a file was created", case.target);
}

fn the_running_check_tells_running_from_not_running(case: &Case, adapter: &dyn Adapter) {
    assert_eq!(
        adapter.is_running(&case.running),
        RunState::Running,
        "{}",
        case.target
    );
    assert_eq!(
        adapter.is_running(&case.idle),
        RunState::NotRunning,
        "{}",
        case.target
    );
}
