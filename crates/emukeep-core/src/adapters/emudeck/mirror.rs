use crate::adapters::version::VersionTables;
use crate::adapters::{AdapterError, Mirrored};
use crate::intent::{NativeEntry, Setting, Value};

use super::JSON;

const NULL: &str = "null";

pub(super) fn expand(
    target: &str,
    tables: &VersionTables,
    entries: &[NativeEntry],
) -> Result<Mirrored, AdapterError> {
    let mut mirrored = Mirrored::default();
    for entry in entries.iter().filter(|e| e.key.file == JSON) {
        let Some(twin) = tables.twin(&entry.key) else {
            mirrored.warnings.push(format!(
                "{} has no copy in settings.sh that emukeep knows of: EmuDeck's launchers will not see it until EmuDeck applies its settings again",
                entry.key
            ));
            continue;
        };
        if entries.iter().any(|other| &other.key == twin) {
            return Err(AdapterError::MirrorConflict {
                target: target.to_owned(),
                key: entry.key.to_string(),
                twin: twin.to_string(),
            });
        }
        let setting = match &entry.setting {
            Setting::Set(value) => Setting::Set(value.clone()),
            Setting::Unset => Setting::Set(Value::String(NULL.to_owned())),
        };
        mirrored.entries.push(NativeEntry {
            key: twin.clone(),
            setting,
            ..entry.clone()
        });
    }
    Ok(mirrored)
}
