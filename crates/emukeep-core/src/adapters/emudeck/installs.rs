//! Finding EmuDeck: its app keeps its settings in `~/.config/EmuDeck`.

use std::collections::BTreeMap;

use super::{JSON, SH};
use crate::adapters::codec::{self, Format};
use crate::adapters::version::VersionScheme;
use crate::adapters::{Host, Install, InstallKind};
use crate::intent::{NativeKey, Value};

const CONFIG: &str = ".config/EmuDeck";

/// The install, when `settings.json` is there: the app has run. Its version is the app's own
/// `version` setting, when the file gives one.
pub(super) fn detect(host: &Host) -> Option<Install> {
    let dir = host.home.join(CONFIG);
    let json = settings_json(host);
    json.is_file().then(|| Install {
        kind: InstallKind::Native,
        version: version(&json),
        files: BTreeMap::from([(JSON.to_owned(), json), (SH.to_owned(), dir.join(SH))]),
        start: None,
    })
}

/// Where the app keeps `settings.json`, whether or not it is there.
pub(super) fn settings_json(host: &Host) -> std::path::PathBuf {
    host.home.join(CONFIG).join(JSON)
}

fn version(json: &std::path::Path) -> Option<crate::adapters::version::Version> {
    let text = std::fs::read_to_string(json).ok()?;
    let file = codec::open(Format::Json, JSON, &text).ok()?;
    match file.get(&NativeKey::new(JSON, None, "version")).ok()?? {
        Value::String(version) => VersionScheme::Dotted.parse(&version),
        _ => None,
    }
}
