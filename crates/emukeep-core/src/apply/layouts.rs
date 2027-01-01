use std::path::PathBuf;

use super::Change;
use super::stage::describe;
use crate::adapters::{Adapter, GameFiles, GlobalFiles, Install, OpenFile, Pins, Unplugged};
use crate::intent::Intent;
use crate::layout::LayoutPlan;

pub trait Layouts {
    fn plan(
        &self,
        intent: &Intent,
        target: &str,
        adapter: &dyn Adapter,
        install: &Install,
    ) -> Result<LayoutPlan, String>;
}

pub fn wanted(adapter: &dyn Adapter, intent: &Intent) -> bool {
    let systems = adapter.layout_systems();
    intent
        .layouts()
        .iter()
        .any(|layout| systems.contains(&layout.system.as_str()))
        || (intent.hotkeys().is_some() && adapter.renders_hotkeys())
}

pub(super) enum Planned {
    Nothing,
    Plan(LayoutPlan),
    Skipped(String),
}

pub(super) fn plan(
    layouts: &dyn Layouts,
    intent: &Intent,
    name: &str,
    adapter: &dyn Adapter,
    install: &Install,
) -> Result<Planned, String> {
    if !wanted(adapter, intent) {
        return Ok(Planned::Nothing);
    }
    let plan = layouts.plan(intent, name, adapter, install)?;
    if adapter.layout_needs_pad_id() && plan.connected.is_empty() {
        return Ok(Planned::Skipped(format!(
            "no pad is connected, or SDL3 could not list them: the layout of {name} is skipped, as it needs the id of a pad"
        )));
    }
    Ok(Planned::Plan(plan))
}

pub(super) fn write_in(
    layouts: &dyn Layouts,
    intent: &Intent,
    name: &str,
    adapter: &dyn Adapter,
    install: &Install,
) -> bool {
    !matches!(
        plan(layouts, intent, name, adapter, install),
        Ok(Planned::Nothing | Planned::Skipped(_))
    )
}

pub(super) struct LaidOut {
    pub own: Vec<OpenFile>,
    pub warnings: Vec<String>,
    pub changes: Vec<Change>,
}

pub(super) fn unplugged(unplugged: Vec<Unplugged>, game: Option<&str>) -> Vec<Change> {
    unplugged
        .into_iter()
        .map(|one| Change::Unplugged {
            player: one.player,
            system: one.system,
            game: game.map(str::to_owned),
        })
        .collect()
}

pub(super) fn stage_global(
    adapter: &dyn Adapter,
    install: &Install,
    plan: &LayoutPlan,
    own: Vec<OpenFile>,
    pins: Pins,
) -> Result<LaidOut, String> {
    let mut files = GlobalFiles::new(own);
    files.pins = pins;
    adapter
        .stage_layout(install, plan, &mut files)
        .map_err(describe)?;
    Ok(LaidOut {
        own: files.own.into_iter().filter(OpenFile::changed).collect(),
        warnings: files.warnings,
        changes: unplugged(files.unplugged, None),
    })
}

pub(super) fn games(adapter: &dyn Adapter, plan: &LayoutPlan) -> Vec<String> {
    let systems = adapter.layout_systems();
    let mut ids: Vec<String> = Vec::new();
    for player in &plan.players {
        for (system, layout) in &player.systems {
            if !systems.contains(&system.as_str()) {
                continue;
            }
            for id in layout.games.keys() {
                if adapter.game_id_problem(id).is_none() && !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
    }
    ids
}

pub(super) fn stage_game(
    adapter: &dyn Adapter,
    install: &Install,
    id: &str,
    plan: &LayoutPlan,
    files: &mut GameFiles,
) -> Result<(), String> {
    adapter
        .stage_layout_game(install, id, plan, files)
        .map_err(describe)
}

pub(super) fn texts<'a>(files: impl Iterator<Item = &'a OpenFile>) -> Vec<(PathBuf, String)> {
    files
        .map(|file| (file.path.clone(), file.codec.render().to_owned()))
        .collect()
}

pub(super) fn written<'a>(
    before: &[(PathBuf, String)],
    files: impl Iterator<Item = &'a OpenFile>,
) -> Vec<PathBuf> {
    files
        .filter(|file| {
            before
                .iter()
                .find(|(path, _)| *path == file.path)
                .is_none_or(|(_, text)| text != file.codec.render())
        })
        .map(|file| file.path.clone())
        .collect()
}
