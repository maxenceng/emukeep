//! PCSX2's per-game files for `prune`.
//!
//! PCSX2 reads a setting from the first of its layers that holds it: the game's `gamesettings/`
//! file, then the input profile the game names (`[EmuCore] InputProfileName`, read from
//! `inputprofiles/`), then `PCSX2.ini` (`LayeredSettingsInterface`, `VMManager::
//! UpdateGameSettingsLayer`). Its game database (`GameIndex.yaml`) is no layer under these: it is
//! applied to the settings after they are read (`VMManager::ApplyGameFixes`), the same whether
//! the game's file holds a key or not, so it cannot make a key worth keeping. A profile that is
//! not there is ignored, so the game then reads the game's own bindings and `PCSX2.ini`'s.
//!
//! Hotkeys leave the profile out (`VMManager::LoadInputBindings`): they are read from the game's
//! file over `PCSX2.ini`, unless the profile sets `[Pad] UseProfileHotkeyBindings`, when they are
//! read from the profile alone.

use super::{AdapterError, GAME_FILE, Install, Pcsx2Adapter, ini};
use crate::adapters::PerGame;
use crate::adapters::prune::{IniGames, Section, ini_games};

fn read(text: &str, section: &str, key: &str) -> Vec<String> {
    ini::values(text, section, key).map(str::to_owned).collect()
}

impl Pcsx2Adapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(None);
        };
        let folders = location.folders()?;
        let config =
            install
                .files
                .get(super::CONFIG)
                .cloned()
                .ok_or_else(|| AdapterError::UnknownFile {
                    target: self.name.clone(),
                    file: super::CONFIG.to_owned(),
                })?;
        ini_games(&IniGames {
            target: &self.name,
            logical: GAME_FILE,
            reader: read,
            base: (super::CONFIG, config),
            games: folders.game_settings,
            profiles: folders.input_profiles,
            profile_key: ("EmuCore", "InputProfileName"),
            own_controls_key: None,
            section,
        })
        .map(Some)
    }
}

fn section(name: &str, profile: Option<&str>) -> Section {
    if !name.eq_ignore_ascii_case("Hotkeys") {
        return Section::Layered;
    }
    let profile_hotkeys = profile.is_some_and(|text| {
        read(text, "Pad", "UseProfileHotkeyBindings")
            .iter()
            .any(|v| v == "true")
    });
    if profile_hotkeys {
        Section::OneFile("PCSX2 reads hotkeys from the input profile alone, which sets them")
    } else {
        Section::OverBase
    }
}
