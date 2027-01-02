use super::{AdapterError, CONFIG, EdenAdapter, GAME_FILE, Install, bindings, plain};
use crate::adapters::PerGame;
use crate::adapters::prune::{QtGames, qt_games};
use crate::intent::NativeKey;

impl EdenAdapter {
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
            never_judged: is_a_players,
        })
        .map(Some)
    }
}

fn is_a_players(key: &NativeKey) -> bool {
    key.section.as_deref() == Some(plain::SECTION) && bindings::player_of(&key.key).is_some()
}
