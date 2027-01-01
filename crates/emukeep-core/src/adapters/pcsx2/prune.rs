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
