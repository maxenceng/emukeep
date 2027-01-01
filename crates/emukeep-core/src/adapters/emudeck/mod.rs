use crate::adapters::version::ShippedTable;
use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, Mirrored, OpenFile, ProbeRecipe, RunState,
    Unsupported, read_file,
};
use super::codec::{self, Format};
use super::host::Host;
use super::process::{ProcessList, run_state, worse};
use super::version;
use crate::intent::{NativeEntry, NativeKey, Value};

mod automap;
mod installs;
mod mirror;

pub use automap::{AutoMap, AutoMapEmulator};

const JSON: &str = "settings.json";
const SH: &str = "settings.sh";

const PROCESSES: [&str; 3] = ["emudeck", "EmuDeck", "EmuDeck.AppImage"];

#[derive(Debug, Clone)]
pub struct EmuDeckAdapter {
    name: String,
    host: Host,
}

impl EmuDeckAdapter {
    pub fn new(name: &str, host: Host) -> Self {
        Self {
            name: name.to_owned(),
            host,
        }
    }

    pub fn automap(&self) -> Result<Option<Vec<AutoMap>>, AdapterError> {
        let Some(install) = installs::detect(&self.host) else {
            return Ok(None);
        };
        let json = self.open(&install, JSON)?;
        let sh = match self.open(&install, SH) {
            Ok(file) => file.codec,
            Err(AdapterError::NotFound { .. }) => codec::open(Format::Shell, SH, "")?,
            Err(err) => return Err(err),
        };
        let deck = self.host.is_steam_deck();
        automap::read(version::emudeck()?, json.codec.as_ref(), sh.as_ref(), deck).map(Some)
    }

    pub fn emulation_path(&self) -> Result<Option<PathBuf>, AdapterError> {
        let Some(install) = installs::detect(&self.host) else {
            return Ok(None);
        };
        let sh = match self.open(&install, SH) {
            Ok(file) => file.codec,
            Err(AdapterError::NotFound { .. }) => return Ok(None),
            Err(err) => return Err(err),
        };
        Ok(match sh.get(&NativeKey::new(SH, None, "emulationPath"))? {
            Some(Value::String(path)) if !path.is_empty() => Some(PathBuf::from(path)),
            _ => None,
        })
    }

    pub fn automap_setting(&self, emulator: AutoMapEmulator) -> String {
        format!(
            "`{}` in {}",
            emulator.json_setting(),
            installs::settings_json(&self.host).display()
        )
    }
}

impl Adapter for EmuDeckAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::EMUDECK)
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        None
    }

    fn installs(&self) -> Vec<Install> {
        installs::detect(&self.host).into_iter().collect()
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let unknown = || AdapterError::UnknownFile {
            target: self.name.clone(),
            file: file.to_owned(),
        };
        let format = match file {
            JSON => Format::Json,
            SH => Format::Shell,
            _ => return Err(unknown()),
        };
        let path = install.files.get(file).ok_or_else(unknown)?;
        let original = read_file(&self.name, file, path)?;
        let codec = codec::open(format, file, &original)?;
        Ok(OpenFile {
            path: path.clone(),
            original,
            codec,
        })
    }

    fn mirror(&self, entries: &[NativeEntry]) -> Result<Mirrored, AdapterError> {
        mirror::expand(&self.name, version::emudeck()?, entries)
    }

    fn game_file(&self, _: &Install, _: &str, _: &str) -> Result<PathBuf, Unsupported> {
        Err(Unsupported {
            what: "per-game files",
        })
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        PROCESSES
            .iter()
            .map(|name| run_state(processes, Some(name), None))
            .fold(RunState::NotRunning, worse)
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        Err(Unsupported {
            what: "placing content",
        }
        .into())
    }
}
