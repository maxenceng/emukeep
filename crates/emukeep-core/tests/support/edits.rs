//! Golden edits on fixtures: each case swaps one piece of the file for another and the rest of
//! the file must come out byte for byte as it went in.

use emukeep_core::adapters::codec::{Codec, open};
use emukeep_core::intent::{NativeKey, Value};

use super::{codec_fixtures, fixtures, read};

pub enum Edit {
    Set(Value),
    Unset,
}

pub struct Case {
    pub fixture: &'static str,
    pub section: Option<&'static str>,
    pub key: &'static str,
    pub edit: Edit,
    /// A piece of the file, with enough around it to be unique, as it stands before the edit.
    pub before: &'static str,
    /// The same piece after it.
    pub after: &'static str,
}

pub fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

pub fn load(fixture: &str) -> (String, Box<dyn Codec>) {
    let path = fixtures().join("codec").join(fixture);
    let format = codec_fixtures()
        .into_iter()
        .find(|(p, _)| *p == path)
        .map(|(_, f)| f)
        .unwrap_or_else(|| panic!("{fixture} is not a codec fixture"));
    let original = read(&path);
    let codec = open(format, fixture, &original).expect("the fixture opens");
    (original, codec)
}

/// Applies the edit and checks the file is the original with `before` swapped for `after` and
/// nothing else different.
pub fn run(case: &Case) {
    let (original, mut codec) = load(case.fixture);
    let key = NativeKey::new(case.fixture, case.section, case.key);
    match &case.edit {
        Edit::Set(value) => codec.set(&key, value).expect("the edit applies"),
        Edit::Unset => codec.unset(&key).expect("the edit applies"),
    }
    assert_eq!(
        original.matches(case.before).count(),
        1,
        "{}: `{}` is not one piece of the file",
        case.fixture,
        case.before.escape_debug()
    );
    let expected = original.replacen(case.before, case.after, 1);
    assert!(
        codec.render() == expected,
        "{} {:?} {}: the edit changed more than `{}`",
        case.fixture,
        case.section,
        case.key,
        case.before.escape_debug()
    );
}

pub fn set(
    fixture: &'static str,
    section: Option<&'static str>,
    key: &'static str,
    value: Value,
    before: &'static str,
    after: &'static str,
) -> Case {
    Case {
        fixture,
        section,
        key,
        edit: Edit::Set(value),
        before,
        after,
    }
}

pub fn unset(
    fixture: &'static str,
    section: Option<&'static str>,
    key: &'static str,
    before: &'static str,
    after: &'static str,
) -> Case {
    Case {
        fixture,
        section,
        key,
        edit: Edit::Unset,
        before,
        after,
    }
}
