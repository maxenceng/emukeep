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

/// What a stored value is called at one version, as [`VersionTables::name_of`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named<'a> {
    /// The name the version's table gives the value.
    Is(&'a str),
    /// A table holds the version, and no name in it is stored as the value.
    NoName,
    /// The key has tables, but none holds the version.
    Unknown,
    /// The key has no enum table: its values are not named.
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
    /// The target dropped the key in a release this version is at or after: it reads nothing
    /// there, so writing a value would do nothing.
    KeyDropped,
    /// An enum table holds this version, and the value is neither one of its names nor one of
    /// its native values.
    NotAValue,
}

/// The largest whole multiplier of the render size a target offers in one range of versions: the
/// cap a display profile's render target is held to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub max: u32,
}

/// The names an enum's values go by in one range of versions, with the value each is stored as.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub values: BTreeMap<String, Value>,
}

/// The words a key that takes one of a set of names accepts in one range of versions. Unlike
/// an [`EnumTable`] the names are what the file holds, so nothing is translated: a word outside
/// the list is a word the target does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordTable {
    pub key: NativeKey,
    pub range: VersionRange,
    pub words: Vec<String>,
}

mod parse;

/// The name a key is written under in one range of versions. `key` is the name the intent uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRename {
    pub key: NativeKey,
    pub range: VersionRange,
    pub written_as: String,
}

/// A key the target no longer reads, from the first release that does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedKey {
    pub key: NativeKey,
    /// The first version that dropped the key; every later one has too.
    pub from: Version,
}

/// The form an id (a controller's, a game's) takes in one range of versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdForm {
    pub id: String,
    pub range: VersionRange,
    pub form: String,
}

/// A key whose value the target copies into another file, which the target's own launchers read.
/// A write to `key` goes to `twin` too, so the two never disagree. It holds for every version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub key: NativeKey,
    pub twin: NativeKey,
}

/// The SDL an emulator reads input through in one range of versions, and the hints it sets
/// before SDL starts: what `pads` must enumerate with to see the pads as the emulator does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdlTable {
    pub range: VersionRange,
    /// The SDL major version the emulator reads input through: 2 or 3.
    pub major: u8,
    /// The hints, as `(name, value)` in the order the emulator sets them.
    pub hints: Vec<(String, String)>,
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

/// Something a build of an emulator does that an import step would otherwise do for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ability {
    /// It boots a decrypted disc image (`.iso`) as it is, so it need not be extracted.
    BootsIso,
    /// It boots an encrypted Redump disc image with the disc key (`.dkey`) of its name beside it,
    /// so it need not be decrypted.
    BootsEncryptedIso,
}

impl Ability {
    /// Every ability, in the order an error lists them.
    pub const ALL: [Self; 2] = [Self::BootsIso, Self::BootsEncryptedIso];

    /// The name a table row gives it.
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
        self.enums.iter().any(|table| about(&table.key, key))
            || self.renames.iter().any(|rename| about(&rename.key, key))
            || self.dropped.iter().any(|dropped| about(&dropped.key, key))
    }

    /// Whether writing `value` on `key` takes knowing the version: a name is translated by it, and
    /// a key renamed or dropped in some version is called, or is there at all, according to it. A
    /// number, or the key unset (`None`), on a key that only has names is written as it is.
    pub fn needs_version(&self, key: &NativeKey, value: Option<&Value>) -> bool {
        self.renames.iter().any(|rename| about(&rename.key, key))
            || self.dropped.iter().any(|dropped| about(&dropped.key, key))
            || (matches!(value, Some(Value::String(_)))
                && self.enums.iter().any(|table| about(&table.key, key)))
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
        if value.is_some() && self.dropped(key, version).is_some() {
            return Err(TranslationGap::KeyDropped);
        }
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

    /// Why `value`, written on `key`, cannot be written at `version`: what `translate` refuses,
    /// said so a person can act on it. `None` when it can be written. `apply` refuses with it and
    /// `doctor` reports it, so the two say it the same way.
    pub fn refusal(
        &self,
        key: &NativeKey,
        value: Option<&Value>,
        version: &Version,
    ) -> Option<String> {
        let gap = self.translate(key, value, version).err()?;
        let at = self.scheme.format(version);
        // Only a string reaches a name gap: any other value is written as it is.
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

    /// The warning for a number written on a key whose names these tables translate: it is
    /// written as it is, whatever the number means in the version it lands in. Names the one to
    /// write instead when `version` is known and has one for the number.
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

    /// The enum table for `key` that holds `version`.
    pub fn enum_table(&self, key: &NativeKey, version: &Version) -> Lookup<&EnumTable> {
        lookup(
            &self.enums,
            |table| (about(&table.key, key), &table.range),
            version,
        )
    }

    /// The name `version` gives the stored `value` of `key`: the reverse of [`translate`](Self::translate),
    /// which is how a config is read back with the tables of the version that wrote it.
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

    /// The largest whole multiplier the target offers on the resolution `key` at `version`.
    /// [`Lookup::Unknown`] for a version newer than every range, and so for one that could not be
    /// read: the caller cannot cap the multiplier.
    pub fn scale(&self, key: &NativeKey, version: &Version) -> Lookup<&ScaleTable> {
        lookup(
            &self.scales,
            |table| (about(&table.key, key), &table.range),
            version,
        )
    }

    /// The words `key` accepts in `version`. [`Lookup::Unknown`] for a version newer than every
    /// range, and so for one that could not be read: the caller writes and warns.
    pub fn words(&self, key: &NativeKey, version: &Version) -> Lookup<&WordTable> {
        lookup(
            &self.words,
            |table| (about(&table.key, key), &table.range),
            version,
        )
    }

    /// Whether any range of words is about `key`.
    pub fn takes_words(&self, key: &NativeKey) -> bool {
        self.words.iter().any(|table| about(&table.key, key))
    }

    /// The name `key` is written under in `version`.
    pub fn rename(&self, key: &NativeKey, version: &Version) -> Lookup<&KeyRename> {
        lookup(&self.renames, |r| (about(&r.key, key), &r.range), version)
    }

    /// The record of `key` being dropped, when `version` is at or after the release that dropped
    /// it.
    pub fn dropped(&self, key: &NativeKey, version: &Version) -> Option<&DroppedKey> {
        self.dropped
            .iter()
            .find(|dropped| about(&dropped.key, key) && &dropped.from <= version)
    }

    /// The key a write to `key` is copied to, when the target mirrors `key` into another file.
    pub fn twin(&self, key: &NativeKey) -> Option<&NativeKey> {
        self.mirrors
            .iter()
            .find(|mirror| &mirror.key == key)
            .map(|mirror| &mirror.twin)
    }

    /// The SDL the target reads input through at `version`. A version that is not known, or is
    /// newer than every row, gets the newest row: SDL moves forward, and an emulator's hints are
    /// the likelier to hold for a later build than for an earlier one.
    pub fn sdl(&self, version: Option<&Version>) -> Option<&SdlTable> {
        version
            .and_then(|version| self.sdl.iter().find(|row| row.range.contains(version)))
            .or_else(|| {
                self.sdl
                    .iter()
                    .max_by(|a, b| a.range.from.cmp(&b.range.from))
            })
    }

    /// Whether the target reads its compressed game files (`.nsz`, `.xcz`) as they are at
    /// `version`, when their NCZ are block-compressed: a solid NCZ is read by no version, and the
    /// caller tells it from the file. A version that cannot be read does not: a build that may
    /// not read them would be handed a file it cannot open.
    pub fn reads_compressed(&self, version: Option<&Version>) -> bool {
        version.is_some_and(|version| self.compressed.iter().any(|range| range.contains(version)))
    }

    /// The first version that reads compressed game files as they are, when one does.
    pub fn reads_compressed_from(&self) -> Option<&Version> {
        self.compressed
            .iter()
            .filter_map(|range| range.from.as_ref())
            .min()
    }

    /// Whether the target has `ability` at `version`. A version that cannot be read has none: the
    /// step it makes needless is then done, which works on every build.
    pub fn has(&self, ability: Ability, version: Option<&Version>) -> bool {
        version.is_some_and(|version| {
            self.abilities
                .iter()
                .any(|(named, range)| *named == ability && range.contains(version))
        })
    }

    /// The first version that has `ability`, when one does.
    pub fn has_from(&self, ability: Ability) -> Option<&Version> {
        self.abilities
            .iter()
            .filter(|(named, _)| *named == ability)
            .filter_map(|(_, range)| range.from.as_ref())
            .min()
    }

    /// The form the ids called `id` take in `version`.
    pub fn id_form(&self, id: &str, version: &Version) -> Lookup<&IdForm> {
        lookup(&self.id_forms, |f| (f.id == id, &f.range), version)
    }
}

/// Whether a row on `tabled` is about `key`: the same key, or one in any file of that extension when
/// the row's file is `*.<extension>`, for a target that names files after what they belong to.
fn about(tabled: &NativeKey, key: &NativeKey) -> bool {
    let file = match tabled.file.strip_prefix('*') {
        Some(extension) => key.file.ends_with(extension),
        None => tabled.file == key.file,
    };
    file && tabled.section == key.section && tabled.key == key.key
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
mod ability_tests;
#[cfg(test)]
mod compressed_tests;
#[cfg(test)]
mod sdl_tests;
#[cfg(test)]
mod tests;
