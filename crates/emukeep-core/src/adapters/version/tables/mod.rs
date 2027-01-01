use std::collections::BTreeMap;
use std::fmt;

use super::{Version, VersionRange, VersionScheme};
use crate::intent::{NativeKey, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup<T> {
    Found(T),
    Unknown,
    NotTabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named<'a> {
    Is(&'a str),
    NoName,
    Unknown,
    NotTabled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Translation<'a> {
    AsWritten,
    Named(&'a Value),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationGap {
    KeyUnknown,
    NameUnknown,
    KeyDropped,
    NotAValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub max: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub values: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub words: Vec<String>,
}

mod parse;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRename {
    pub key: NativeKey,
    pub range: VersionRange,
    pub written_as: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedKey {
    pub key: NativeKey,
    pub from: Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdForm {
    pub id: String,
    pub range: VersionRange,
    pub form: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub key: NativeKey,
    pub twin: NativeKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdlTable {
    pub range: VersionRange,
    pub major: u8,
    pub hints: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct VersionTables {
    scheme: VersionScheme,
    enums: Vec<EnumTable>,
    scales: Vec<ScaleTable>,
    words: Vec<WordTable>,
    renames: Vec<KeyRename>,
    dropped: Vec<DroppedKey>,
    id_forms: Vec<IdForm>,
    mirrors: Vec<Mirror>,
    sdl: Vec<SdlTable>,
    compressed: Vec<VersionRange>,
    abilities: Vec<(Ability, VersionRange)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ability {
    BootsIso,
    BootsEncryptedIso,
}

impl Ability {
    pub const ALL: [Self; 2] = [Self::BootsIso, Self::BootsEncryptedIso];

    pub fn name(self) -> &'static str {
        match self {
            Self::BootsIso => "boots_iso",
            Self::BootsEncryptedIso => "boots_encrypted_iso",
        }
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ability| ability.name() == name)
    }
}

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
    pub fn parse(scheme: VersionScheme, text: &str) -> Result<Self, TableError> {
        parse::parse(scheme, text)
    }

    pub fn scheme(&self) -> VersionScheme {
        self.scheme
    }

    pub fn version(&self, text: &str) -> Option<Version> {
        self.scheme.parse(text)
    }

    pub fn is_tabled(&self, key: &NativeKey) -> bool {
        self.enums.iter().any(|table| about(&table.key, key))
            || self.renames.iter().any(|rename| about(&rename.key, key))
            || self.dropped.iter().any(|dropped| about(&dropped.key, key))
    }

    pub fn needs_version(&self, key: &NativeKey, value: Option<&Value>) -> bool {
        self.renames.iter().any(|rename| about(&rename.key, key))
            || self.dropped.iter().any(|dropped| about(&dropped.key, key))
            || (matches!(value, Some(Value::String(_)))
                && self.enums.iter().any(|table| about(&table.key, key)))
    }

    pub fn translate(
        &self,
        key: &NativeKey,
        value: Option<&Value>,
        version: &Version,
    ) -> Result<Translation<'_>, TranslationGap> {
        if value.is_some() && self.dropped(key, version).is_some() {
            return Err(TranslationGap::KeyDropped);
        }
        if let Lookup::Unknown = self.rename(key, version) {
            return Err(TranslationGap::KeyUnknown);
        }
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

    pub fn refusal(
        &self,
        key: &NativeKey,
        value: Option<&Value>,
        version: &Version,
    ) -> Option<String> {
        let gap = self.translate(key, value, version).err()?;
        let at = self.scheme.format(version);
        let name = match value {
            Some(Value::String(name)) => name.as_str(),
            _ => "",
        };
        Some(match gap {
            TranslationGap::KeyDropped => {
                let release = self
                    .dropped(key, version)
                    .map_or_else(String::new, |dropped| self.scheme.format(&dropped.from));
                format!("{key} was dropped in {release}: version {at} no longer reads it")
            }
            TranslationGap::KeyUnknown => format!("{key} has no known name at version {at}"),
            TranslationGap::NotAValue => {
                format!("{key} = \"{name}\": `{name}` is not a value at version {at}")
            }
            TranslationGap::NameUnknown => {
                format!("{key} = \"{name}\" has no translation at version {at}")
            }
        })
    }

    pub fn number_warning(
        &self,
        key: &NativeKey,
        value: Option<&Value>,
        version: Option<&Version>,
    ) -> Option<String> {
        let value @ Value::Integer(number) = value? else {
            return None;
        };
        if !self.enums.iter().any(|table| about(&table.key, key)) {
            return None;
        }
        let name = match version.map(|version| self.enum_table(key, version)) {
            Some(Lookup::Found(table)) => table.values.iter().find(|(_, native)| *native == value),
            Some(Lookup::Unknown | Lookup::NotTabled) | None => None,
        };
        let instead = name.map_or_else(String::new, |(name, _)| format!("; write `{name}`"));
        Some(format!(
            "`{key}` = {number} is written as it is: another version can give the number another meaning{instead}"
        ))
    }

    pub fn enum_table(&self, key: &NativeKey, version: &Version) -> Lookup<&EnumTable> {
        lookup(
            &self.enums,
            |table| (about(&table.key, key), &table.range),
            version,
        )
    }

    pub fn name_of(&self, key: &NativeKey, value: &Value, version: &Version) -> Named<'_> {
        match self.enum_table(key, version) {
            Lookup::Found(table) => table
                .values
                .iter()
                .find(|(_, stored)| *stored == value)
                .map_or(Named::NoName, |(name, _)| Named::Is(name)),
            Lookup::Unknown => Named::Unknown,
            Lookup::NotTabled => Named::NotTabled,
        }
    }

    pub fn scale(&self, key: &NativeKey, version: &Version) -> Lookup<&ScaleTable> {
        lookup(
            &self.scales,
            |table| (about(&table.key, key), &table.range),
            version,
        )
    }

    pub fn words(&self, key: &NativeKey, version: &Version) -> Lookup<&WordTable> {
        lookup(
            &self.words,
            |table| (about(&table.key, key), &table.range),
            version,
        )
    }

    pub fn takes_words(&self, key: &NativeKey) -> bool {
        self.words.iter().any(|table| about(&table.key, key))
    }

    pub fn rename(&self, key: &NativeKey, version: &Version) -> Lookup<&KeyRename> {
        lookup(&self.renames, |r| (about(&r.key, key), &r.range), version)
    }

    pub fn dropped(&self, key: &NativeKey, version: &Version) -> Option<&DroppedKey> {
        self.dropped
            .iter()
            .find(|dropped| about(&dropped.key, key) && &dropped.from <= version)
    }

    pub fn twin(&self, key: &NativeKey) -> Option<&NativeKey> {
        self.mirrors
            .iter()
            .find(|mirror| &mirror.key == key)
            .map(|mirror| &mirror.twin)
    }

    pub fn sdl(&self, version: Option<&Version>) -> Option<&SdlTable> {
        version
            .and_then(|version| self.sdl.iter().find(|row| row.range.contains(version)))
            .or_else(|| {
                self.sdl
                    .iter()
                    .max_by(|a, b| a.range.from.cmp(&b.range.from))
            })
    }

    pub fn reads_compressed(&self, version: Option<&Version>) -> bool {
        version.is_some_and(|version| self.compressed.iter().any(|range| range.contains(version)))
    }

    pub fn reads_compressed_from(&self) -> Option<&Version> {
        self.compressed
            .iter()
            .filter_map(|range| range.from.as_ref())
            .min()
    }

    pub fn has(&self, ability: Ability, version: Option<&Version>) -> bool {
        version.is_some_and(|version| {
            self.abilities
                .iter()
                .any(|(named, range)| *named == ability && range.contains(version))
        })
    }

    pub fn has_from(&self, ability: Ability) -> Option<&Version> {
        self.abilities
            .iter()
            .filter(|(named, _)| *named == ability)
            .filter_map(|(_, range)| range.from.as_ref())
            .min()
    }

    pub fn id_form(&self, id: &str, version: &Version) -> Lookup<&IdForm> {
        lookup(&self.id_forms, |f| (f.id == id, &f.range), version)
    }
}

fn about(tabled: &NativeKey, key: &NativeKey) -> bool {
    let file = match tabled.file.strip_prefix('*') {
        Some(extension) => key.file.ends_with(extension),
        None => tabled.file == key.file,
    };
    file && tabled.section == key.section && tabled.key == key.key
}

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
mod ability_tests;
#[cfg(test)]
mod compressed_tests;
#[cfg(test)]
mod sdl_tests;
#[cfg(test)]
mod tests;
