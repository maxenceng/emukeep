//! Whether each entry that needs a translation (an enum name, a renamed key) has one at the
//! version of each install.

use super::{Check, Status};
use crate::adapters::version::{Lookup, Version, VersionScheme, VersionTables};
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
    let (Some(scheme), Some(tables)) = (adapter.version_scheme(), adapter.version_tables()) else {
        return None;
    };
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
    let mut gaps = Vec::new();
    for install in installs {
        let Some(version) = &install.version else {
            gaps.push(format!(
                "the version of an install of {name} could not be read, so {} translated \
                 entries cannot be checked",
                entries.len()
            ));
            continue;
        };
        for entry in &entries {
            gaps.extend(gap(tables, scheme, version, entry));
        }
    }
    gaps.dedup();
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
fn gap(
    tables: &VersionTables,
    scheme: VersionScheme,
    version: &Version,
    entry: &NativeEntry,
) -> Option<String> {
    let at = scheme.format(version);
    if let Lookup::Unknown = tables.rename(&entry.key, version) {
        return Some(format!("{} has no known name at version {at}", entry.key));
    }
    // A name is a string; a number is the native value, written as it is.
    let Setting::Set(Value::String(value)) = &entry.setting else {
        return None;
    };
    match tables.enum_table(&entry.key, version) {
        Lookup::Found(table) if table.values.contains_key(value) => None,
        Lookup::Found(_) => Some(format!(
            "{} = \"{value}\": `{value}` is not a value at version {at}",
            entry.key
        )),
        Lookup::Unknown => Some(format!(
            "{} = \"{value}\" has no translation at version {at}",
            entry.key
        )),
        Lookup::NotTabled => None,
    }
}
