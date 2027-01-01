use super::version::{Lookup, Translation};
use super::{Adapter, Install};
use crate::intent::{NativeEntry, Setting};

#[derive(Default)]
pub struct Translated {
    pub entries: Vec<NativeEntry>,
    pub warnings: Vec<String>,
}

pub fn translate_entries(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[&NativeEntry],
) -> Result<Translated, String> {
    let Some(tables) = adapter.version_tables().map_err(|err| err.to_string())? else {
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
            if !tables.is_tabled(&entry.key) {
                return Ok(entry);
            }
            let value = match &entry.setting {
                Setting::Set(value) => Some(value),
                Setting::Unset => None,
            };
            warnings.extend(tables.number_warning(&entry.key, value, install.version.as_ref()));
            let Some(version) = &install.version else {
                if !tables.needs_version(&entry.key, value) {
                    return Ok(entry);
                }
                return Err(format!(
                    "the version of {} could not be read, so {} cannot be translated",
                    adapter.target(),
                    entry.key
                ));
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
        .collect::<Result<_, String>>()?;
    Ok(Translated { entries, warnings })
}
