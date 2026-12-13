//! Turning the intent's entries into what one install of a target reads: enum names become the
//! install's native values and renamed keys take the name the install knows them by. What the
//! version tables refuse is refused here, as it is for `doctor`.

use crate::adapters::version::{Lookup, Translation};
use crate::adapters::{Adapter, Install};
use crate::intent::{NativeEntry, Setting};

/// `entries` as `install` reads them. The reason, when one cannot be written there: the target is
/// refused whole, so nothing of it is written in part.
pub(super) fn entries(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[&NativeEntry],
) -> Result<Vec<NativeEntry>, String> {
    let Some(tables) = adapter.version_tables() else {
        return Ok(entries.iter().map(|&entry| entry.clone()).collect());
    };
    entries
        .iter()
        .map(|&entry| {
            let mut entry = entry.clone();
            if !tables.is_tabled(&entry.key) {
                return Ok(entry);
            }
            let Some(version) = &install.version else {
                return Err(format!(
                    "the version of {} could not be read, so {} cannot be translated",
                    adapter.target(),
                    entry.key
                ));
            };
            let value = match &entry.setting {
                Setting::Set(value) => Some(value),
                Setting::Unset => None,
            };
            if let Some(refusal) = tables.refusal(&entry.key, value, version) {
                return Err(refusal);
            }
            if let Ok(Translation::Named(native)) = tables.translate(&entry.key, value, version) {
                entry.setting = Setting::Set(native.clone());
            }
            if let Lookup::Found(rename) = tables.rename(&entry.key, version) {
                entry.key.key.clone_from(&rename.written_as);
            }
            Ok(entry)
        })
        .collect()
}
