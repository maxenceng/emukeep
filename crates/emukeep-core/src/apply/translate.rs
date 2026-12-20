//! Turning the intent's entries into what one install of a target reads: enum names become the
//! install's native values and renamed keys take the name the install knows them by. What the
//! version tables refuse is refused here, as it is for `doctor`.

use crate::adapters::version::{Lookup, Translation};
use crate::adapters::{Adapter, Install};
use crate::intent::{NativeEntry, Setting};

/// Entries as an install reads them, and what is worth saying about those written as they are.
#[derive(Default)]
pub(super) struct Translated {
    pub entries: Vec<NativeEntry>,
    pub warnings: Vec<String>,
}

/// `entries` as `install` reads them. The reason, when one cannot be written there: the target is
/// refused whole, so nothing of it is written in part.
pub(super) fn entries(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[&NativeEntry],
) -> Result<Translated, String> {
    let Some(tables) = adapter.version_tables() else {
        return Ok(Translated {
            entries: entries.iter().map(|&entry| entry.clone()).collect(),
            ..Translated::default()
        });
    };
    let mut warnings = Vec::new();
    let entries = entries
        .iter()
        .map(|&entry| {
            let mut entry = entry.clone();
            let known = adapter.table_key(&entry.key);
            if !tables.is_tabled(&known) {
                return Ok(entry);
            }
            let value = match &entry.setting {
                Setting::Set(value) => Some(value),
                Setting::Unset => None,
            };
            warnings.extend(tables.number_warning(&known, value, install.version.as_ref()));
            let Some(version) = &install.version else {
                if !tables.needs_version(&known, value) {
                    return Ok(entry);
                }
                return Err(format!(
                    "the version of {} could not be read, so {} cannot be translated",
                    adapter.target(),
                    entry.key
                ));
            };
            if let Some(refusal) = tables.refusal(&known, value, version) {
                return Err(refusal);
            }
            if let Ok(Translation::Named(native)) = tables.translate(&known, value, version) {
                entry.setting = Setting::Set(native.clone());
            }
            if let Lookup::Found(rename) = tables.rename(&known, version) {
                entry.key.key.clone_from(&rename.written_as);
            }
            Ok(entry)
        })
        .collect::<Result<_, String>>()?;
    Ok(Translated { entries, warnings })
}
