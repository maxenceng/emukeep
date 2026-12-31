//! Whether each entry that needs a translation (an enum name, a renamed key) has one at the
//! version of each install. What needs one is the version tables' call, made by
//! [`VersionTables::needs_version`]; this only reports its gaps.

use super::{Check, Status};
use crate::adapters::version::{Version, VersionTables};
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
    let check = format!("translations of {name}");
    let tables = match adapter.version_tables() {
        Ok(tables) => tables?,
        Err(err) => return Some(Check::new(check, Status::Missing, err.to_string())),
    };
    let entries: Vec<&NativeEntry> = intent
        .entries()
        .iter()
        .filter(|entry| entry.target == name && tables.needs_version(&entry.key, set(entry)))
        .collect();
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
            "write the native value instead of a name, leave out a key that was renamed or dropped, \
             or use an emukeep that knows this version",
        )
    })
}

/// What `entry` lacks at `version`, if anything.
fn gap(tables: &VersionTables, version: &Version, entry: &NativeEntry) -> Option<String> {
    tables.refusal(&entry.key, set(entry), version)
}

/// The value `entry` sets; `None` when it unsets its key.
fn set(entry: &NativeEntry) -> Option<&Value> {
    match &entry.setting {
        Setting::Set(value) => Some(value),
        Setting::Unset => None,
    }
}
