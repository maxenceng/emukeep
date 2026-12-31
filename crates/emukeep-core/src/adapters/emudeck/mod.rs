//! The EmuDeck adapter: the settings of the EmuDeck app, which its launcher scripts read.
//!
//! The app keeps its settings in `settings.json`; when it applies them it copies some into
//! variables of `settings.sh`, which the launchers source. A write to such a mirrored key goes to
//! both files, which [`Adapter::mirror`] asks of the caller; what is mirrored is version data.
//! AutoMap, the launchers' rewrite of three emulators' pad bindings, is read with
//! [`EmuDeckAdapter::automap`].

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

/// The logical file of the app's settings.
const JSON: &str = "settings.json";
/// The logical file of the variables the launchers source.
const SH: &str = "settings.sh";

/// What the app is called in the process list: the executable inside its AppImage, and the
/// AppImage itself.
const PROCESSES: [&str; 3] = ["emudeck", "EmuDeck", "EmuDeck.AppImage"];

/// The adapter of the target called `name` in the intent.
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

    /// Whether AutoMap is on for each of Dolphin, Cemu and Ryubing, by EmuDeck's own launcher
    /// rules, and by what `settings.json` would make of it. `None` when EmuDeck is not installed.
    /// A file that is there and cannot be read is an error, not a state.
    ///
    /// A `settings.sh` that is not there sets nothing, as the launchers source nothing from it.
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

    /// The folder EmuDeck keeps the ROMs, BIOS and downloaded media under (`emulationPath` of its
    /// `settings.sh`), when EmuDeck is installed and says. A `settings.sh` that is there and
    /// cannot be read is an error.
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

    /// The setting that turns AutoMap off for `emulator`, as the person who opens the file reads
    /// it: its key and the file that holds it.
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
        // The app rewrites `settings.json` while it runs, and on exit.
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
