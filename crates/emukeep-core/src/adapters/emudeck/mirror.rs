//! Writing a mirrored key as a pair: the copy of each setting EmuDeck's launchers read.

use crate::adapters::version::VersionTables;
use crate::adapters::{AdapterError, Mirrored};
use crate::intent::{NativeEntry, Setting, Value};

use super::JSON;

/// The word `jq` writes into `settings.sh` for a key `settings.json` does not hold.
const NULL: &str = "null";

/// The copy of each entry on a `settings.json` key whose twin is known, and a warning for each
/// entry whose twin is not. An entry on a twin that the intent also sets on its original is
/// refused.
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
        // What `jq` makes of a key that is gone.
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
