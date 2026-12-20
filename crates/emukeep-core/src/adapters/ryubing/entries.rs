//! Judging the intent's entries for `Config.json` before they are written, by what Ryubing can
//! read at the install's version.
//!
//! Ryubing reads `Config.json` into a typed object, and one value it cannot read makes it rename
//! the whole file to `Config.json.<time>.invalid` and start on defaults (1.4.0 on: a word the enum
//! does not have, a value of another JSON type); through 1.3.3 a word it does not have falls back
//! to the enum's first. So an entry whose value Ryubing would refuse is refused here, with what it
//! takes, and a word that a build newer than the source read might know is written with a warning.
//! A missing key is read as 0, false or null and not as its default (`JsonSerializer` leaves the
//! property as the type has it), so removing a key is refused, and a key the file lacks is written
//! with a warning.

use std::path::Path;

use super::CONFIG;
use super::game;
use super::globals::is_global_only;
use super::installs::Location;
use super::schema;
use crate::adapters::adapter::read_file;
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::version::{Lookup, Version, VersionTables};
use crate::adapters::{AdapterError, Install};
use crate::intent::{NativeEntry, NativeKey, Scope, Setting, Value};

/// What judging the entries of one install needs.
pub(super) struct Judge<'a> {
    pub target: &'a str,
    pub location: &'a Location,
    pub install: &'a Install,
    pub tables: &'a VersionTables,
}

impl Judge<'_> {
    fn refuse(&self, reason: String) -> AdapterError {
        AdapterError::FileRefused {
            target: self.target.to_owned(),
            file: CONFIG.to_owned(),
            reason,
        }
    }

    /// Refuses the first entry Ryubing could not read and returns the warnings of the rest.
    pub fn check(&self, entries: &[&NativeEntry]) -> Result<Vec<String>, AdapterError> {
        let mut warnings = Vec::new();
        let mut files = Files::default();
        let ryubing: Vec<&NativeEntry> = entries
            .iter()
            .copied()
            .filter(|entry| entry.key.file == CONFIG)
            .collect();
        for entry in &ryubing {
            let key = &entry.key;
            if key.section.is_none() && key.key == "version" {
                return Err(self.refuse(format!(
                    "`{key}` is the version of the file's layout, which Ryubing migrates by itself and which emukeep never changes: a version newer than the build's makes Ryubing rename the file and start on defaults"
                )));
            }
            let value = match &entry.setting {
                Setting::Set(value) => value,
                Setting::Unset => {
                    return Err(self.refuse(format!(
                        "`{key}` cannot be unset: Ryubing reads a key the file lacks as 0, false or null, not as its default; give it the value you want"
                    )));
                }
            };
            self.judge_value(entry, value, &mut files, &mut warnings)?;
            self.warn_if_missing(entry, &ryubing, &mut files, &mut warnings)?;
        }
        Ok(warnings)
    }

    fn judge_value(
        &self,
        entry: &NativeEntry,
        value: &Value,
        files: &mut Files,
        warnings: &mut Vec<String>,
    ) -> Result<(), AdapterError> {
        let key = &entry.key;
        if let Some(reason) = schema::mismatch(key, value) {
            return Err(self.refuse(reason));
        }
        if schema::kind_of(key).is_none()
            && let Some(held) = self.held(entry, files)?
            && !same_json_type(&held, value)
        {
            return Err(self.refuse(format!(
                "`{key}` holds {} in the file: {} is another JSON type, and Ryubing would refuse the whole file",
                schema::describe(&held),
                schema::describe(value)
            )));
        }
        let Value::String(word) = value else {
            return Ok(());
        };
        let listed = word_key(key);
        if !self.tables.takes_words(&listed) {
            return Ok(());
        }
        let at = self.install.version.as_ref();
        match at.map(|version| self.tables.words(&listed, version)) {
            Some(Lookup::Found(table)) if !table.words.contains(word) => Err(self.refuse(format!(
                "`{key}` = \"{word}\": Ryubing {} has no such name; it has {}",
                self.at(at),
                table.words.join(", ")
            ))),
            Some(Lookup::Found(_)) => Ok(()),
            Some(Lookup::Unknown | Lookup::NotTabled) | None => {
                warnings.push(format!(
                    "`{key}` = \"{word}\" is written without a check: Ryubing {} is not a version whose names were read, and one it cannot read makes it start on defaults",
                    self.at(at)
                ));
                Ok(())
            }
        }
    }

    fn at(&self, version: Option<&Version>) -> String {
        version.map_or_else(
            || "of an unknown version".to_owned(),
            |version| self.tables.scheme().format(version),
        )
    }

    /// What the file the entry is for holds at its key, before the run.
    fn held(&self, entry: &NativeEntry, files: &mut Files) -> Result<Option<Value>, AdapterError> {
        Ok(match files.of(self, entry)? {
            Some(file) => file.get(&entry.key)?,
            None => None,
        })
    }

    /// Warns when the file the entry is for lacks its key: Ryubing may not have migrated a key of
    /// a newer build in yet, or the key is a typo.
    fn warn_if_missing(
        &self,
        entry: &NativeEntry,
        all: &[&NativeEntry],
        files: &mut Files,
        warnings: &mut Vec<String>,
    ) -> Result<(), AdapterError> {
        let key = &entry.key;
        let holds = |codec: &dyn Codec| codec.get(key).map(|held| held.is_some());
        let (path, present) = match &entry.scope {
            Scope::Game { id, .. } => {
                let path = self.location.game_file(id);
                match files.game(self, id)? {
                    Some(file) => (path, holds(file)? || inherits(all, key)),
                    // A new game's file is a copy of the global one as the run leaves it.
                    None => {
                        let global = files.global(self)?;
                        let present = match global {
                            Some(file) => holds(file)?,
                            None => true,
                        } || sets_globally(all, key);
                        (path, present)
                    }
                }
            }
            _ => {
                let path = self.install.files[CONFIG].clone();
                match files.global(self)? {
                    Some(file) => (path, holds(file)?),
                    None => (path, true),
                }
            }
        };
        if !present {
            warnings.push(format!(
                "{} holds no value for `{key}`: it is written, but Ryubing may not know the key (a typo, or a key of a newer build that it has not migrated in yet)",
                path.display()
            ));
        }
        Ok(())
    }
}

/// Whether a global entry gives `key` its value in a game's file that does not set it.
fn inherits(all: &[&NativeEntry], key: &NativeKey) -> bool {
    sets_globally(all, key) && !is_global_only(key)
}

fn sets_globally(all: &[&NativeEntry], key: &NativeKey) -> bool {
    all.iter().any(|entry| {
        entry.key == *key
            && entry.scope == Scope::Global
            && matches!(entry.setting, Setting::Set(_))
    })
}

/// `key` as the version tables name it: an array item is called `*`.
fn word_key(key: &NativeKey) -> NativeKey {
    let section = key.section.as_deref().map(|section| {
        section
            .split('/')
            .map(|part| {
                if part.bytes().all(|b| b.is_ascii_digit()) && !part.is_empty() {
                    "*"
                } else {
                    part
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    });
    NativeKey::new(&key.file, section.as_deref(), &key.key)
}

/// Whether two values are of one JSON type: numbers are one, whole or not.
fn same_json_type(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::String(_), Value::String(_))
            | (Value::Boolean(_), Value::Boolean(_))
            | (
                Value::Integer(_) | Value::Float(_),
                Value::Integer(_) | Value::Float(_)
            )
    )
}

/// The files the entries are about, read from disk once each.
#[derive(Default)]
struct Files {
    global: Option<Option<Box<dyn Codec>>>,
    games: Vec<(String, Option<Box<dyn Codec>>)>,
}

impl Files {
    /// The global file, or `None` when it is not there: `apply` refuses that with the path.
    fn global(&mut self, judge: &Judge<'_>) -> Result<Option<&dyn Codec>, AdapterError> {
        if self.global.is_none() {
            let path = &judge.install.files[CONFIG];
            self.global = Some(open(judge.target, path)?);
        }
        Ok(self.global.as_ref().and_then(|file| file.as_deref()))
    }

    fn game(&mut self, judge: &Judge<'_>, id: &str) -> Result<Option<&dyn Codec>, AdapterError> {
        if !self.games.iter().any(|(known, _)| known == id) {
            game::check(id).map_err(|reason| judge.refuse(reason))?;
            let file = open(judge.target, &judge.location.game_file(id))?;
            self.games.push((id.to_owned(), file));
        }
        Ok(self
            .games
            .iter()
            .find(|(known, _)| known == id)
            .and_then(|(_, file)| file.as_deref()))
    }

    /// The file `entry` is written to.
    fn of(
        &mut self,
        judge: &Judge<'_>,
        entry: &NativeEntry,
    ) -> Result<Option<&dyn Codec>, AdapterError> {
        match &entry.scope {
            Scope::Game { id, .. } => self.game(judge, id),
            _ => self.global(judge),
        }
    }
}

fn open(target: &str, path: &Path) -> Result<Option<Box<dyn Codec>>, AdapterError> {
    match read_file(target, CONFIG, path) {
        Ok(text) => Ok(Some(codec::open(Format::Json, CONFIG, &text)?)),
        Err(AdapterError::NotFound { .. }) => Ok(None),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_array_item_in_a_section_is_a_star_for_the_tables() {
        let key = NativeKey::new(CONFIG, Some("input_config/0"), "backend");
        assert_eq!(
            word_key(&key),
            NativeKey::new(CONFIG, Some("input_config/*"), "backend")
        );
        let nested = NativeKey::new(CONFIG, Some("player_input_assignments/1/devices/0"), "type");
        assert_eq!(
            word_key(&nested).section.as_deref(),
            Some("player_input_assignments/*/devices/*")
        );
        let plain = NativeKey::new(CONFIG, None, "aspect_ratio");
        assert_eq!(word_key(&plain), plain);
    }

    #[test]
    fn numbers_are_one_json_type_and_text_and_flags_are_others() {
        assert!(same_json_type(&Value::Integer(1), &Value::Float(1.5)));
        assert!(!same_json_type(&Value::Boolean(true), &Value::Integer(1)));
        assert!(!same_json_type(
            &Value::String("a".into()),
            &Value::Boolean(true)
        ));
    }
}
