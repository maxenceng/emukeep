use super::Change;
use crate::adapters::{Adapter, GameFiles, Install, Pins};
use crate::intent::{Intent, Scope};

#[derive(Default)]
pub(super) struct Removed {
    pub changes: Vec<Change>,
    pub warnings: Vec<String>,
}

pub(super) fn stage(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    install: &Install,
    games: &mut Vec<(String, GameFiles)>,
) -> Removed {
    let mut removed = Removed::default();
    let on_disk = match adapter.games_to_check_for_a_layout(install) {
        Ok(ids) => ids,
        Err(err) => {
            removed
                .warnings
                .push(format!("no removed layout of {name} is undone: {err}"));
            return removed;
        }
    };
    for id in on_disk
        .into_iter()
        .filter(|id| !has_a_layout(adapter, intent, id))
    {
        let held = games.iter().position(|(game, _)| *game == id);
        let mut fresh = held.is_none().then(|| GameFiles::of(Vec::new()));
        let files = match (&mut fresh, held) {
            (Some(files), _) => files,
            (None, Some(at)) => &mut games[at].1,
            (None, None) => continue,
        };
        files.own_pins = own_pins(intent, name, &id);
        match adapter.stage_layout_removal(install, &id, files) {
            Ok(players) => {
                removed
                    .changes
                    .extend(players.into_iter().map(|one| Change::LayoutRemoved {
                        player: one.player,
                        system: one.system,
                        game: id.clone(),
                    }));
            }
            Err(err) => removed.warnings.push(format!(
                "the removed layout of game {id} is not undone for {name}: {err}"
            )),
        }
        removed.warnings.append(&mut files.warnings);
        if let Some(files) = fresh
            && files.changed().next().is_some()
        {
            games.push((id, files));
        }
    }
    removed
}

pub(super) fn own_pins(intent: &Intent, name: &str, id: &str) -> Pins {
    Pins::of(intent.entries().iter().filter(|entry| {
        entry.target == name && matches!(&entry.scope, Scope::Game { id: game, .. } if game == id)
    }))
}

fn has_a_layout(adapter: &dyn Adapter, intent: &Intent, id: &str) -> bool {
    let systems = adapter.layout_systems();
    intent
        .layouts()
        .iter()
        .any(|layout| systems.contains(&layout.system.as_str()) && layout.games.contains_key(id))
}
