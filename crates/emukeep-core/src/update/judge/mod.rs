#[cfg(test)]
mod tests;

use crate::adapters::ProbedEntry;
use crate::adapters::version::{Lookup, Named, Version, VersionTables};
use crate::intent::{NativeKey, Setting, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Class {
    Kept,
    Renamed { to: String },
    Dropped,
    Reset { now: Option<Value> },
    MeaningChanged { was: String, now: Option<String> },
}

impl Class {
    pub fn holds(&self) -> bool {
        matches!(self, Self::Kept)
    }
}

pub trait ReadBack {
    fn get(&self, file: &str, game: Option<&str>, key: &NativeKey)
    -> Result<Option<Value>, String>;

    fn at_default(
        &self,
        _file: &str,
        _game: Option<&str>,
        _key: &NativeKey,
    ) -> Result<bool, String> {
        Ok(false)
    }
}

pub struct Facts<'a> {
    pub tables: Option<&'a VersionTables>,
    pub installed: Option<&'a Version>,
    pub candidate: &'a Version,
}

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
        (None, Some(_)) if after.at_default(file, game, written)? => Class::Kept,
        (Some(_), None) => Class::Dropped,
        (None, Some(now)) => Class::Reset { now: Some(now) },
        (Some(held), Some(now)) if *held == now => meaning(probed, held, facts),
        (Some(_), Some(now)) => Class::Reset { now: Some(now) },
    })
}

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
