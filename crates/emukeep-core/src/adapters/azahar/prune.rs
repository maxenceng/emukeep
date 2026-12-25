//! Azahar's per-game files for `prune`: `custom/<TITLEID>.ini` over the global `qt-config.ini`,
//! as [`qt_games`] reads them.

use super::{AdapterError, AzaharAdapter, CONFIG, GAME_FILE, Install};
use crate::adapters::PerGame;
use crate::adapters::prune::{QtGames, qt_games};

impl AzaharAdapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(None);
        };
        let Some(games) = location
            .game_file("x")
            .parent()
            .map(std::path::Path::to_owned)
        else {
            return Ok(None);
        };
        qt_games(&QtGames {
            target: &self.name,
            logical: GAME_FILE,
            global: (CONFIG, location.config()),
            games,
        })
        .map(Some)
    }
}
