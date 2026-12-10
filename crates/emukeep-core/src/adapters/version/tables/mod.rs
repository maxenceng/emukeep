//! Version tables: what is known about a target's enums, key renames and id forms, each valid
//! for a range of versions.

use std::collections::BTreeMap;
use std::fmt;

use super::{Version, VersionRange, VersionScheme};
use crate::intent::{NativeKey, Value};

/// What a lookup found for a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup<T> {
    /// The table whose range holds the version.
    Found(T),
    /// The key has tables, but none holds this version: it is newer than every range (or falls
    /// in a gap). Callers write native values, warn, and refuse translations they cannot vouch for.
    Unknown,
    /// No table is about this key at all.
    NotTabled,
}

/// What a value written on a tabled key becomes at one version.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Translation<'a> {
    /// The value is native (a number, or a string the enum stores as it is): written as it is.
    AsWritten,
    /// The value is an enum name, stored as this native value.
    Named(&'a Value),
}

/// Why a value on a tabled key cannot be written at a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationGap {
    /// The key is renamed in some versions, and no rename range holds this one.
    KeyUnknown,
    /// The value is a name, and no enum range holds this version.
    NameUnknown,
    /// An enum table holds this version, and the value is neither one of its names nor one of
    /// its native values.
    NotAValue,
}

/// The names an enum's values go by in one range of versions, with the value each is stored as.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub values: BTreeMap<String, Value>,
}

mod parse;

/// The name a key is written under in one range of versions. `key` is the name the intent uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRename {
    pub key: NativeKey,
    pub range: VersionRange,
    pub written_as: String,
}

/// The form an id (a controller's, a game's) takes in one range of versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdForm {
    pub id: String,
    pub range: VersionRange,
    pub form: String,
}

/// All the tables of one target.
///
/// The tables keep the [`VersionScheme`] they were parsed with, and that scheme is the target's:
/// an adapter with tables answers [`Adapter::version_scheme`](crate::adapters::Adapter::version_scheme)
/// with [`VersionTables::scheme`] rather than naming a scheme again, so the versions it looks up
/// are always read the way the ranges were.
#[derive(Debug, Clone)]
pub struct VersionTables {
    scheme: VersionScheme,
    enums: Vec<EnumTable>,
    renames: Vec<KeyRename>,
    id_forms: Vec<IdForm>,
}

/// Why a table is refused: the file it is compiled from, the line, and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for TableError {}

impl VersionTables {
    /// Parses a table file, reading its versions with `scheme`.
    pub fn parse(scheme: VersionScheme, text: &str) -> Result<Self, TableError> {
        parse::parse(scheme, text)
    }

    /// How these tables, and the target's versions, are read.
    pub fn scheme(&self) -> VersionScheme {
        self.scheme
    }

    /// `text` read as a version of this target; `None` when it is not one.
    pub fn version(&self, text: &str) -> Option<Version> {
        self.scheme.parse(text)
    }

    /// Whether an enum or a rename is about `key` in any version: an entry on it may need
    /// translating, which only its install's version can tell.
    pub fn is_tabled(&self, key: &NativeKey) -> bool {
        self.enums.iter().any(|table| &table.key == key)
            || self.renames.iter().any(|rename| &rename.key == key)
    }

    /// What `value`, written on `key`, becomes at `version`; `None` is the key unset, which still
    /// needs the key's name. `apply` writes what this returns and `doctor` reports its gaps, so
    /// the two never disagree on what needs a translation.
    pub fn translate(
        &self,
        key: &NativeKey,
        value: Option<&Value>,
        version: &Version,
    ) -> Result<Translation<'_>, TranslationGap> {
        if let Lookup::Unknown = self.rename(key, version) {
            return Err(TranslationGap::KeyUnknown);
        }
        // A number is the native value; only a string can be a name.
        let Some(value @ Value::String(name)) = value else {
            return Ok(Translation::AsWritten);
        };
        match self.enum_table(key, version) {
            Lookup::NotTabled => Ok(Translation::AsWritten),
            Lookup::Unknown => Err(TranslationGap::NameUnknown),
            Lookup::Found(table) => match table.values.get(name) {
                Some(native) => Ok(Translation::Named(native)),
                None if table.values.values().any(|native| native == value) => {
                    Ok(Translation::AsWritten)
                }
                None => Err(TranslationGap::NotAValue),
            },
        }
    }

    /// The enum table for `key` that holds `version`.
    pub fn enum_table(&self, key: &NativeKey, version: &Version) -> Lookup<&EnumTable> {
        lookup(
            &self.enums,
            |table| (&table.key == key, &table.range),
            version,
        )
    }

    /// The name `key` is written under in `version`.
    pub fn rename(&self, key: &NativeKey, version: &Version) -> Lookup<&KeyRename> {
        lookup(&self.renames, |r| (&r.key == key, &r.range), version)
    }

    /// The form the ids called `id` take in `version`.
    pub fn id_form(&self, id: &str, version: &Version) -> Lookup<&IdForm> {
        lookup(&self.id_forms, |f| (f.id == id, &f.range), version)
    }
}

/// The item about the subject whose range holds `version`.
fn lookup<'a, T>(
    items: &'a [T],
    about: impl Fn(&T) -> (bool, &VersionRange),
    version: &Version,
) -> Lookup<&'a T> {
    let mut tabled = false;
    for item in items {
        let (is_about, range) = about(item);
        if is_about {
            tabled = true;
            if range.contains(version) {
                return Lookup::Found(item);
            }
        }
    }
    if tabled {
        Lookup::Unknown
    } else {
        Lookup::NotTabled
    }
}

#[cfg(test)]
mod tests;
