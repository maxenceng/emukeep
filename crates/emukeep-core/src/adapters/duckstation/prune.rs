//! DuckStation's per-game files for `prune`.
//!
//! DuckStation reads a setting from the first of its layers that holds it: the game's
//! `gamesettings/` file, then the input profile the game names (`[ControllerPorts]
//! InputProfileName`, read from `inputprofiles/` unless `UseGameSettingsForController` is on), then
//! `settings.ini` (`System::UpdateGameSettingsLayer`). Its game database is no layer under these:
//! its compatibility settings are applied to the settings after they are read
//! (`GameDatabase::Entry::ApplySettings`), the same whether the game's file holds a key or not.

use super::{AdapterError, GAME_FILE, Install};
use super::{DuckstationAdapter, ini};
use crate::adapters::PerGame;
use crate::adapters::prune::{IniGames, ini_games};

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
        })
        .map(Some)
    }
}
