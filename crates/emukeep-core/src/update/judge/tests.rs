use std::collections::BTreeMap;

use super::*;
use crate::adapters::version::{VersionScheme, VersionTables};
use crate::intent::{NativeEntry, NativeKey, Place, Scope, Setting, Value};

const SCHEME: VersionScheme = VersionScheme::Dotted;

fn v(text: &str) -> Version {
    SCHEME.parse(text).expect("a version")
}

/// `backend` is named `low`/`high` before 2.0 and `low`/`mid`/`high` from it, so a stored 1 is
/// `high` before and `mid` from 2.0. `old_name` is renamed to `new_name` from 2.0, and `gone` is
/// dropped from 2.0.
const TABLES: &str = r#"
[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "backend"
until = "2.0"
values = { low = 0, high = 1 }

[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "backend"
from = "2.0"
until = "3.0"
values = { low = 0, mid = 1, high = 2 }

[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "mode"
until = "2.0"
values = { a = 0, b = 1 }

[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "mode"
from = "2.0"
until = "3.0"
values = { a = 0 }

[[rename]]
file = "qt-config.ini"
section = "UI"
key = "old_name"
until = "2.0"
written_as = "old_name"

[[rename]]
file = "qt-config.ini"
section = "UI"
key = "old_name"
from = "2.0"
until = "3.0"
written_as = "new_name"

[[dropped]]
file = "qt-config.ini"
section = "UI"
key = "gone"
from = "2.0"
"#;

fn tables() -> VersionTables {
    VersionTables::parse(SCHEME, TABLES).expect("valid tables")
}

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new("qt-config.ini", Some(section), key)
}

/// What the build's save holds, by key, and the keys it marked as at its own default.
#[derive(Default)]
struct Saved(BTreeMap<NativeKey, Value>, Vec<NativeKey>);

impl Saved {
    fn holding(mut self, key: NativeKey, value: Value) -> Self {
        self.0.insert(key, value);
        self
    }

    fn at_its_default(mut self, key: NativeKey, value: Value) -> Self {
        self.1.push(key.clone());
        self.holding(key, value)
    }
}

impl ReadBack for Saved {
    fn get(&self, _: &str, _: Option<&str>, key: &NativeKey) -> Result<Option<Value>, String> {
        Ok(self.0.get(key).cloned())
    }

    fn at_default(&self, _: &str, _: Option<&str>, key: &NativeKey) -> Result<bool, String> {
        Ok(self.1.contains(key))
    }
}

struct Unreadable;

impl ReadBack for Unreadable {
    fn get(&self, _: &str, _: Option<&str>, _: &NativeKey) -> Result<Option<Value>, String> {
        Err("qt-config.ini is not valid".to_owned())
    }
}

fn entry(key: NativeKey, setting: Setting) -> ProbedEntry {
    let at = Place {
        file: "emulators/eden.toml".into(),
        line: 1,
    };
    let intent = NativeEntry {
        target: "eden".to_owned(),
        scope: Scope::Global,
        key: key.clone(),
        setting: setting.clone(),
        at,
    };
    ProbedEntry {
        entry: intent,
        file: "qt-config.ini".to_owned(),
        game: None,
        written_key: key,
        written: setting,
    }
}

fn set(key: NativeKey, value: Value) -> ProbedEntry {
    entry(key, Setting::Set(value))
}

fn judged(
    probed: &ProbedEntry,
    held: Option<Value>,
    candidate: &str,
    tables: Option<&VersionTables>,
    after: &dyn ReadBack,
) -> Result<Class, String> {
    let installed = v("1.0");
    let candidate = v(candidate);
    judge(
        probed,
        held.as_ref(),
        &Facts {
            tables,
            installed: Some(&installed),
            candidate: &candidate,
        },
        after,
    )
}

#[test]
fn a_value_the_build_saved_as_it_was_staged_is_kept() {
    let fps = key("UI", "fps");
    let probed = set(fps.clone(), Value::Integer(60));
    let after = Saved::default().holding(fps, Value::Integer(60));

    let class = judged(&probed, Some(Value::Integer(60)), "1.5", None, &after);

    assert_eq!(class, Ok(Class::Kept));
}

#[test]
fn a_key_that_holds_another_value_was_reset_and_says_which() {
    let fps = key("UI", "fps");
    let probed = set(fps.clone(), Value::Integer(60));
    let after = Saved::default().holding(fps, Value::Integer(30));

    let class = judged(&probed, Some(Value::Integer(60)), "1.5", None, &after);

    assert_eq!(
        class,
        Ok(Class::Reset {
            now: Some(Value::Integer(30))
        })
    );
}

#[test]
fn a_key_the_build_left_out_of_its_save_is_dropped() {
    let probed = set(key("UI", "fps"), Value::Integer(60));

    let class = judged(
        &probed,
        Some(Value::Integer(60)),
        "1.5",
        None,
        &Saved::default(),
    );

    assert_eq!(class, Ok(Class::Dropped));
}

#[test]
fn an_unset_key_is_kept_while_it_stays_out_and_reset_when_the_build_writes_it_back() {
    let fps = key("UI", "fps");
    let probed = entry(fps.clone(), Setting::Unset);

    assert_eq!(
        judged(&probed, None, "1.5", None, &Saved::default()),
        Ok(Class::Kept)
    );
    let written = Saved::default().holding(fps, Value::Integer(30));
    assert_eq!(
        judged(&probed, None, "1.5", None, &written),
        Ok(Class::Reset {
            now: Some(Value::Integer(30))
        })
    );
}

#[test]
fn a_key_the_candidates_tables_call_something_else_is_renamed_with_the_new_key_as_a_hint() {
    let old = key("UI", "old_name");
    let probed = set(old.clone(), Value::Integer(1));
    // The build kept the old key in the file: it is still renamed, as the build no longer reads it.
    let after = Saved::default().holding(old, Value::Integer(1));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(1)),
        "2.0",
        Some(&tables),
        &after,
    );

    assert_eq!(
        class,
        Ok(Class::Renamed {
            to: "new_name".to_owned()
        })
    );
}

#[test]
fn a_rename_that_starts_after_the_candidate_is_no_rename_of_it() {
    let old = key("UI", "old_name");
    let probed = set(old.clone(), Value::Integer(1));
    let after = Saved::default().holding(old, Value::Integer(1));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(1)),
        "1.9.9",
        Some(&tables),
        &after,
    );

    assert_eq!(class, Ok(Class::Kept), "the boundary is the new name's");
}

#[test]
fn a_key_the_candidates_tables_say_it_dropped_is_dropped_even_when_the_file_still_holds_it() {
    let gone = key("UI", "gone");
    let probed = set(gone.clone(), Value::Integer(1));
    let after = Saved::default().holding(gone.clone(), Value::Integer(1));
    let tables = tables();

    assert_eq!(
        judged(
            &probed,
            Some(Value::Integer(1)),
            "2.0",
            Some(&tables),
            &after
        ),
        Ok(Class::Dropped)
    );
    // Unsetting a key the build no longer reads has nothing left to hold.
    let unset = entry(gone, Setting::Unset);
    assert_eq!(
        judged(&unset, None, "2.0", Some(&tables), &Saved::default()),
        Ok(Class::Kept)
    );
}

#[test]
fn the_same_stored_value_under_another_name_in_the_candidates_table_changed_meaning() {
    let backend = key("Renderer", "backend");
    // `high` is stored as 1 by version 1.0; the candidate's table calls 1 `mid`.
    let probed = set(backend.clone(), Value::String("high".to_owned()));
    let after = Saved::default().holding(backend, Value::Integer(1));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(1)),
        "2.0",
        Some(&tables),
        &after,
    );

    assert_eq!(
        class,
        Ok(Class::MeaningChanged {
            was: "high".to_owned(),
            now: Some("mid".to_owned())
        })
    );
}

#[test]
fn a_number_written_where_the_names_moved_changed_meaning_too() {
    let backend = key("Renderer", "backend");
    let probed = set(backend.clone(), Value::Integer(1));
    let after = Saved::default().holding(backend, Value::Integer(1));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(1)),
        "2.0",
        Some(&tables),
        &after,
    );

    assert_eq!(
        class,
        Ok(Class::MeaningChanged {
            was: "high".to_owned(),
            now: Some("mid".to_owned())
        })
    );
}

#[test]
fn a_candidate_newer_than_every_table_cannot_name_a_value_so_it_says_nothing_of_its_meaning() {
    let backend = key("Renderer", "backend");
    let probed = set(backend.clone(), Value::Integer(1));
    let after = Saved::default().holding(backend, Value::Integer(1));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(1)),
        "3.0",
        Some(&tables),
        &after,
    );

    assert_eq!(class, Ok(Class::Kept));
}

#[test]
fn a_value_that_kept_its_name_across_the_tables_is_kept() {
    let backend = key("Renderer", "backend");
    let probed = set(backend.clone(), Value::String("low".to_owned()));
    let after = Saved::default().holding(backend, Value::Integer(0));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(0)),
        "2.0",
        Some(&tables),
        &after,
    );

    assert_eq!(class, Ok(Class::Kept));
}

#[test]
fn a_save_that_cannot_be_read_is_no_class() {
    let probed = set(key("UI", "fps"), Value::Integer(60));

    let class = judged(&probed, Some(Value::Integer(60)), "1.5", None, &Unreadable);

    assert_eq!(class, Err("qt-config.ini is not valid".to_owned()));
}

#[test]
fn a_stored_value_the_candidates_table_gave_no_name_to_changed_meaning_to_nothing() {
    let mode = key("Renderer", "mode");
    let probed = set(mode.clone(), Value::String("b".to_owned()));
    let after = Saved::default().holding(mode, Value::Integer(1));
    let tables = tables();

    let class = judged(
        &probed,
        Some(Value::Integer(1)),
        "2.0",
        Some(&tables),
        &after,
    );

    assert_eq!(
        class,
        Ok(Class::MeaningChanged {
            was: "b".to_owned(),
            now: None
        })
    );
}

#[test]
fn a_value_the_build_saved_as_its_own_default_is_what_it_holds() {
    // Qt emulators save a value equal to their default with `key\default=true`.
    let fps = key("UI", "fps");
    let at_60 = Saved::default().at_its_default(fps.clone(), Value::Integer(60));
    let at_30 = Saved::default().at_its_default(fps.clone(), Value::Integer(30));

    assert_eq!(
        judged(
            &set(fps.clone(), Value::Integer(60)),
            Some(Value::Integer(60)),
            "1.5",
            None,
            &at_60
        ),
        Ok(Class::Kept)
    );
    assert_eq!(
        judged(
            &set(fps.clone(), Value::Integer(60)),
            Some(Value::Integer(60)),
            "1.5",
            None,
            &at_30
        ),
        Ok(Class::Reset {
            now: Some(Value::Integer(30))
        })
    );
    // An unset key asks for the build's own default, which is what it saved.
    assert_eq!(
        judged(&entry(fps, Setting::Unset), None, "1.5", None, &at_30),
        Ok(Class::Kept)
    );
}
