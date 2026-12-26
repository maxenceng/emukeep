//! DuckStation's per-game files for `prune`.
//!
//! DuckStation reads a setting from the first of its layers that holds it: the game's
//! `gamesettings/` file, then the input profile the game names (`[ControllerPorts]
//! InputProfileName`, read from `inputprofiles/` unless `UseGameSettingsForController` is on), then
//! `settings.ini` (`System::UpdateGameSettingsLayer`). Its game database is no layer under these:
//! its compatibility settings are applied to the settings after they are read
//! (`GameDatabase::Entry::ApplySettings`), the same whether the game's file holds a key or not.
//!
//! Controller settings are not layered (`System::GetControllerSettingsLayer` and its siblings):
//! the pad types, bindings, multitap, input sources and hotkeys are read from one file alone, the
//! profile, the game's file or `settings.ini`. A game's own controller key is therefore read from
//! nothing else when the game keeps its own controls, and is always kept.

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

/// The sections DuckStation reads from one file alone: `[ControllerPorts]`, `[Pad<n>]`,
/// `[InputSources]` and `[Hotkeys]`.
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
