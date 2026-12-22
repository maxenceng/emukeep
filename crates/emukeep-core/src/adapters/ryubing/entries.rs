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
use super::schema::{self, Kind};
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
        let held = self.held(entry, files)?;
        // A build newer than the source read may keep a key as another type: its file says so.
        let kind = schema::kind_of(key).filter(|kind| {
            self.is_checked() || held.as_ref().is_none_or(|held| kind.is_json_type_of(held))
        });
        if kind.is_some() {
            if let Some(reason) = schema::mismatch(key, value) {
                return Err(self.refuse(reason));
            }
        } else if let Some(held) = &held {
            if !same_json_type(held, value) {
                return Err(self.refuse(format!(
                    "`{key}` holds {} in the file: {} is another JSON type, and Ryubing would refuse the whole file",
                    schema::describe(held),
                    schema::describe(value)
                )));
            }
            if matches!((held, value), (Value::Integer(_), Value::Float(_))) {
                warnings.push(format!(
                    "`{key}` = {} is written without a check: the file holds {}, and if Ryubing takes only whole numbers there it starts on defaults",
                    schema::describe(value),
                    schema::describe(held)
                ));
            }
        }
        let Value::String(word) = value else {
            return Ok(());
        };
        if kind == Some(Kind::Text) {
            return Ok(());
        }
        let listed = word_key(key);
        if !self.tables.takes_words(&listed) {
            warnings.push(format!(
                "`{key}` = \"{word}\" is written without a check: emukeep does not know which words Ryubing has for it, and one it cannot read makes it start on defaults"
            ));
            return Ok(());
        }
        let at = self.install.version.as_ref();
        match at.map(|version| self.tables.words(&listed, version)) {
            Some(Lookup::Found(table)) if !table.words.contains(word) => Err(self.refuse(format!(
                "`{key}` = \"{word}\": Ryubing {} has no such word; it has {}",
                self.at(at),
                table.words.join(", ")
            ))),
            Some(Lookup::Found(_)) => Ok(()),
            Some(Lookup::Unknown | Lookup::NotTabled) | None => {
                warnings.push(format!(
                    "`{key}` = \"{word}\" is written without a check: Ryubing {} is not a version whose words were read, and one it cannot read makes it start on defaults",
                    self.at(at)
                ));
                Ok(())
            }
        }
    }

    /// Whether the install's version is one whose source was read: the word lists cover the same
    /// releases for every key.
    fn is_checked(&self) -> bool {
        let read = NativeKey::new(CONFIG, None, "aspect_ratio");
        self.install
            .version
            .as_ref()
            .is_some_and(|version| matches!(self.tables.words(&read, version), Lookup::Found(_)))
    }

    fn at(&self, version: Option<&Version>) -> String {
        version.map_or_else(
            || "of an unknown version".to_owned(),
            |version| self.tables.scheme().format(version),
        )
    }

    /// What the file the entry is for holds at its key, before the run.
    fn held(&self, entry: &NativeEntry, files: &mut Files) -> Result<Option<Value>, AdapterError> {
        if let Scope::Game { id, .. } = &entry.scope
            && let Some(file) = files.game(self, id)?
        {
            return Ok(file.get(&entry.key)?);
        }
        // A new game's file is a copy of the global one.
        Ok(match files.global(self)? {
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
        let mut lacking = Vec::new();
        if let Scope::Game { id, .. } = &entry.scope {
            if let Some(file) = files.game(self, id)? {
                if !holds(file)? {
                    lacking.push(self.location.game_file(id));
                }
            } else if let Some(global) = files.global(self)?
                && !holds(global)?
                && !sets_globally(all, key)
            {
                // A new game's file is a copy of the global one as the run leaves it.
                lacking.push(self.location.game_file(id));
            }
        } else {
            if let Some(file) = files.global(self)?
                && !holds(file)?
            {
                lacking.push(self.install.files[CONFIG].clone());
            }
            // The entry is written to the file of each game the intent names too.
            for id in followers(all, key) {
                if let Some(file) = files.game(self, id)?
                    && !holds(file)?
                {
                    lacking.push(self.location.game_file(id));
                }
            }
        }
        for path in lacking {
            warnings.push(format!(
                "{} holds no value for `{key}`: it is written, but Ryubing may not know the key (a typo, or a key of a newer build that it has not migrated in yet)",
                path.display()
            ));
        }
        Ok(())
    }
}

/// The games whose file a global entry on `key` is written to: those with entries that do not set
/// the key, when Ryubing reads it from a game's file.
fn followers<'a>(all: &[&'a NativeEntry], key: &NativeKey) -> Vec<&'a str> {
    if is_global_only(key) {
        return Vec::new();
    }
    let mut ids: Vec<&str> = Vec::new();
    for entry in all {
        if let Scope::Game { id, .. } = &entry.scope
            && !ids.contains(&id.as_str())
        {
            ids.push(id);
        }
    }
    ids.retain(|id| {
        !all.iter().any(|entry| {
            entry.key == *key && matches!(&entry.scope, Scope::Game { id: game, .. } if game == id)
        })
    });
    ids
}

/// Whether the run sets `key` in the global file: a global entry, or one of the matched display
/// profile, which is written as a global one.
fn sets_globally(all: &[&NativeEntry], key: &NativeKey) -> bool {
    all.iter().any(|entry| {
        entry.key == *key
            && matches!(entry.scope, Scope::Global | Scope::Profile(_))
            && matches!(entry.setting, Setting::Set(_))
    })
}

/// `key` as the version tables name it: the place of an item in a list is `*`, and so is the name of
/// a hotkey, as all of them take the same words.
fn word_key(key: &NativeKey) -> NativeKey {
    let section = key.section.as_deref().map(schema::starred);
    let name = match section.as_deref() {
        Some("hotkeys") => "*",
        _ => &key.key,
    };
    NativeKey::new(&key.file, section.as_deref(), name)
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
        let hotkey = NativeKey::new(CONFIG, Some("hotkeys"), "pause");
        assert_eq!(word_key(&hotkey).key, "*");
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
