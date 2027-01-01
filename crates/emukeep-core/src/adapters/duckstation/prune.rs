use super::{AdapterError, GAME_FILE, Install};
use super::{DuckstationAdapter, ini};
use crate::adapters::PerGame;
use crate::adapters::prune::{IniGames, Section, ini_games};

impl DuckstationAdapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(None);
        };
        let folders = location.folders()?;
        ini_games(&IniGames {
            target: &self.name,
            logical: GAME_FILE,
            reader: ini::values,
            base: (super::CONFIG, location.config()),
            games: folders.game_settings,
            profiles: folders.input_profiles,
            profile_key: ("ControllerPorts", "InputProfileName"),
            own_controls_key: Some(("ControllerPorts", "UseGameSettingsForController")),
            section,
        })
        .map(Some)
    }
}

fn section(name: &str, _profile: Option<&str>) -> Section {
    let pad = name
        .strip_prefix("Pad")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if pad || ["ControllerPorts", "InputSources", "Hotkeys"].contains(&name) {
        Section::OneFile(
            "DuckStation reads controller settings from one file alone, not through the layers",
        )
    } else {
        Section::Layered
    }
}
