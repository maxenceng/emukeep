//! Whether each entry that needs a translation (an enum name, a renamed key) has one at the
//! version of each install. What needs one is the version tables' call, made by
//! [`VersionTables::translate`]; this only reports its gaps.

use super::{Check, Status};
use crate::adapters::version::{TranslationGap, Version, VersionTables};
use crate::adapters::{Adapter, Install};
use crate::intent::{Intent, NativeEntry, Setting, Value};

/// The check for target `name`; `None` for a target with no version tables, whose entries are
/// written as they are.
pub(super) fn check(
    name: &str,
    adapter: &dyn Adapter,
    installs: &[Install],
    intent: &Intent,
) -> Option<Check> {
    let tables = adapter.version_tables()?;
    let entries: Vec<&NativeEntry> = intent
        .entries()
        .iter()
        .filter(|entry| entry.target == name && tables.is_tabled(&entry.key))
        .collect();
    let check = format!("translations of {name}");
    if entries.is_empty() {
        return Some(Check::new(
            check,
            Status::Ready,
            "no entry needs a translation",
        ));
    }
    let mut gaps: Vec<String> = Vec::new();
    let mut push = |gap: String| {
        // Two installs at one version would otherwise name each gap twice.
        if !gaps.contains(&gap) {
            gaps.push(gap);
        }
    };
    for install in installs {
        let Some(version) = &install.version else {
            push(format!(
                "the version of an install of {name} could not be read, so {} translated \
                 entries cannot be checked",
                entries.len()
            ));
            continue;
        };
        for entry in &entries {
            if let Some(gap) = gap(tables, version, entry) {
                push(gap);
            }
        }
    }
    Some(if gaps.is_empty() {
        Check::new(
            check,
            Status::Ready,
            format!(
                "{} entries have a translation at every install's version",
                entries.len()
            ),
        )
    } else {
        Check::new(check, Status::Missing, gaps.join("; ")).fix(
            "write the native value instead of the name, or use an emukeep that knows this version",
        )
    })
}

/// What `entry` lacks at `version`, if anything.
fn gap(tables: &VersionTables, version: &Version, entry: &NativeEntry) -> Option<String> {
    let value = match &entry.setting {
        Setting::Set(value) => Some(value),
        Setting::Unset => None,
    };
    let at = tables.scheme().format(version);
    let key = &entry.key;
    // Only a string reaches a name gap: any other value is written as it is.
    let name = match value {
        Some(Value::String(name)) => name.as_str(),
        _ => "",
    };
    match tables.translate(key, value, version) {
        Ok(_) => None,
        Err(TranslationGap::KeyDropped) => {
            let release = tables
                .dropped(key, version)
                .map_or_else(String::new, |dropped| tables.scheme().format(&dropped.from));
            Some(format!(
                "{key} was dropped in {release}: version {at} no longer reads it"
            ))
        }
        Err(TranslationGap::KeyUnknown) => Some(format!("{key} has no known name at version {at}")),
        Err(TranslationGap::NotAValue) => Some(format!(
            "{key} = \"{name}\": `{name}` is not a value at version {at}"
        )),
        Err(TranslationGap::NameUnknown) => Some(format!(
            "{key} = \"{name}\" has no translation at version {at}"
        )),
    }
}
