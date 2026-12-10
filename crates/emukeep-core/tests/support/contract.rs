//! The contract every adapter runs against its own fixture homes: an untouched file stays
//! byte-identical, a set or unset changes only its own key, a missing file is not found and
//! nothing is written, and the running check tells running from not running.
//!
//! An adapter's test builds a [`Case`] for each fixture home and calls [`run`].

use std::fs;
use std::io;

use emukeep_core::adapters::{Adapter, AdapterError, ProcessList, RunState, apply_entries};
use emukeep_core::intent::{NativeKey, Value};

use super::homes::{Home, changed_lines, set, unset};

/// What a process list holds. A fake: no test depends on a real running process.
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
}

/// One fixture home of an adapter, and the keys to try against it.
pub struct Case {
    pub target: &'static str,
    /// The logical file the keys are in.
    pub file: &'static str,
    /// Where that file is under the home.
    pub relative_path: &'static str,
    /// A key the file holds, and a value it does not.
    pub change: (NativeKey, Value),
    /// A key the file lacks, in a section it has, and a value to give it.
    pub add: (NativeKey, Value),
    /// A key the file holds that is not the last of its section.
    pub remove: NativeKey,
    /// A key the file lacks.
    pub absent: NativeKey,
    /// Processes that mean the target runs, and processes that do not.
    pub running: FakeProcesses,
    pub idle: FakeProcesses,
}

/// Runs the contract. `adapter` builds the adapter of a fresh copy of the case's home.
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
    let applied = apply_entries(adapter.as_ref(), &adapter.installs()[0], &[]).expect("applied");
    assert!(
        applied.written.is_empty(),
        "{}: wrote with no entries",
        case.target
    );
    assert_eq!(home.read(case.relative_path), before, "{}", case.target);
}

fn a_set_changes_only_its_key(case: &Case, (home, adapter): Fresh) {
    let before = home.read(case.relative_path);
    let (key, value) = &case.change;
    apply_entries(
        adapter.as_ref(),
        &adapter.installs()[0],
        &[set(case.target, key, value.clone())],
    )
    .expect("applied");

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
    let applied = apply_entries(
        adapter.as_ref(),
        &adapter.installs()[0],
        &[set(case.target, key, held)],
    )
    .expect("applied");
    assert!(
        applied.written.is_empty(),
        "{}: rewrote a held value",
        case.target
    );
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
    apply_entries(
        adapter.as_ref(),
        &adapter.installs()[0],
        &[set(case.target, key, value.clone())],
    )
    .expect("applied");

    let (removed, added) = changed_lines(&before, &home.read(case.relative_path));
    // JSON needs a comma after the line the new key follows; that is the only line that may change.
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
    apply_entries(
        adapter.as_ref(),
        &adapter.installs()[0],
        &[unset(case.target, &case.remove)],
    )
    .expect("applied");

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
    let applied = apply_entries(
        adapter.as_ref(),
        &adapter.installs()[0],
        &[unset(case.target, &case.absent)],
    )
    .expect("applied");
    assert!(applied.written.is_empty(), "{}", case.target);
    assert_eq!(home.read(case.relative_path), before, "{}", case.target);
}

fn a_missing_file_is_not_found_and_nothing_is_written(case: &Case, (home, adapter): Fresh) {
    let path = home.path().join(case.relative_path);
    fs::remove_file(&path).expect("remove the file");
    let (key, value) = &case.change;

    let err = apply_entries(
        adapter.as_ref(),
        &adapter.installs()[0],
        &[set(case.target, key, value.clone())],
    )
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
