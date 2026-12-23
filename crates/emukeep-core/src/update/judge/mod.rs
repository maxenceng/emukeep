//! Judging each intent entry against the config a probed build saved: was it kept, renamed,
//! dropped, reset, or did its value mean something else. Pure: the build, the files and the
//! clock are not here.

#[cfg(test)]
mod tests;

use crate::adapters::ProbedEntry;
use crate::adapters::version::{Lookup, Named, Version, VersionTables};
use crate::intent::{NativeKey, Setting, Value};

/// What became of one entry of the intent.
#[derive(Debug, Clone, PartialEq)]
pub enum Class {
    Kept,
    /// The build reads the key under another name.
    Renamed {
        to: String,
    },
    /// The build no longer holds the key.
    Dropped,
    /// The key holds another value.
    Reset {
        now: Option<Value>,
    },
    /// The stored value is what it was, and the build's table calls it something else.
    MeaningChanged {
        was: String,
        now: Option<String>,
    },
}

impl Class {
    /// Whether the intent holds: only a kept entry does.
    pub fn holds(&self) -> bool {
        matches!(self, Self::Kept)
    }
}

/// The config the build saved, read key by key.
pub trait ReadBack {
    /// The value `key` holds in logical file `file` of `game` (the target's own when `None`), as
    /// the build wrote it, even where it marked it as its own default; `None` when it is absent.
    /// The reason, when the file cannot be read.
    fn get(&self, file: &str, game: Option<&str>, key: &NativeKey)
    -> Result<Option<Value>, String>;

    /// Whether the build marked `key` as at its own default (Qt-INI's `key\default=true`, which
    /// an emulator writes when the value is its default). The reason, when the file cannot be read.
    fn at_default(
        &self,
        _file: &str,
        _game: Option<&str>,
        _key: &NativeKey,
    ) -> Result<bool, String> {
        Ok(false)
    }
}

/// What is known of the two versions, besides the file.
pub struct Facts<'a> {
    /// The tables of the target, which the candidate's version reads: `None` for a target with
    /// none, whose entries are judged by value alone.
    pub tables: Option<&'a VersionTables>,
    /// The version the entry was staged for, when it is known.
    pub installed: Option<&'a Version>,
    /// The version of the build that saved the file.
    pub candidate: &'a Version,
}

/// The class of `probed`, which the staged copy held as `held` (`None` for a key staged absent),
/// against what the build saved in `after`. The reason, when the file cannot be read.
///
/// The candidate's tables say first what a value cannot: a key it calls something else is renamed
/// whatever the file holds, and one it dropped is dropped. Then the values are compared, and a
/// value that is the same is looked up by name in the candidate's table, since the same stored
/// value may mean something else there.
pub fn judge(
    probed: &ProbedEntry,
    held: Option<&Value>,
    facts: &Facts<'_>,
    after: &dyn ReadBack,
) -> Result<Class, String> {
    let key = &probed.entry.key;
    if let Some(tables) = facts.tables {
        if let Lookup::Found(rename) = tables.rename(key, facts.candidate)
            && rename.written_as != probed.written_key.key
        {
            return Ok(Class::Renamed {
                to: rename.written_as.clone(),
            });
        }
        if matches!(probed.written, Setting::Set(_))
            && tables.dropped(key, facts.candidate).is_some()
        {
            return Ok(Class::Dropped);
        }
    }
    let (file, game, written) = (&probed.file, probed.game.as_deref(), &probed.written_key);
    let now = after.get(file, game, written)?;
    Ok(match (held, now) {
        (None, None) => Class::Kept,
        // A key staged absent asks for the build's own default, which is what it saved.
        (None, Some(_)) if after.at_default(file, game, written)? => Class::Kept,
        (Some(_), None) => Class::Dropped,
        (None, Some(now)) => Class::Reset { now: Some(now) },
        (Some(held), Some(now)) if *held == now => meaning(probed, held, facts),
        (Some(_), Some(now)) => Class::Reset { now: Some(now) },
    })
}

/// A value the build kept, named by the installed version's table and by the candidate's: the same
/// stored value under another name, or under none, is a change of meaning.
fn meaning(probed: &ProbedEntry, stored: &Value, facts: &Facts<'_>) -> Class {
    let Some(tables) = facts.tables else {
        return Class::Kept;
    };
    let key = &probed.entry.key;
    let was = match facts
        .installed
        .map(|version| tables.name_of(key, stored, version))
    {
        Some(Named::Is(name)) => name.to_owned(),
        _ => match &probed.entry.setting {
            // A name the intent wrote is what it meant, even when the installed version's table
            // cannot be asked.
            Setting::Set(Value::String(name)) if facts.installed.is_none() => name.clone(),
            _ => return Class::Kept,
        },
    };
    match tables.name_of(key, stored, facts.candidate) {
        Named::Is(now) if now != was => Class::MeaningChanged {
            was,
            now: Some(now.to_owned()),
        },
        Named::NoName => Class::MeaningChanged { was, now: None },
        _ => Class::Kept,
    }
}
