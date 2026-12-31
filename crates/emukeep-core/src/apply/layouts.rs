//! The layouts and hotkeys of the intent, staged in a target's files.
//!
//! What the pads are, and so which player a layout is for, is not this context's to know: the
//! command that runs `apply` hands in a [`Layouts`] that answers for one install, so this context
//! names no `controllers` type.

use std::path::PathBuf;

use super::Change;
use super::stage::describe;
use crate::adapters::{Adapter, GameFiles, GlobalFiles, Install, OpenFile, Pins, Unplugged};
use crate::intent::Intent;
use crate::layout::LayoutPlan;

/// Where `apply` gets the plan of the layouts of the intent for one install of a target: the pads
/// it sees, in player order, each with the layout it is given.
pub trait Layouts {
    /// The plan for `install` of `target`, which `adapter` is the adapter of. The reason, when
    /// the layouts of this target are refused: the target is refused with it.
    fn plan(
        &self,
        intent: &Intent,
        target: &str,
        adapter: &dyn Adapter,
        install: &Install,
    ) -> Result<LayoutPlan, String>;
}

/// Whether the intent asks `adapter` for a layout or the hotkeys.
pub fn wanted(adapter: &dyn Adapter, intent: &Intent) -> bool {
    let systems = adapter.layout_systems();
    intent
        .layouts()
        .iter()
        .any(|layout| systems.contains(&layout.system.as_str()))
        || (intent.hotkeys().is_some() && adapter.renders_hotkeys())
}

/// What the layouts of one install are staged as: the plan, or the reason the layout is skipped.
pub(super) enum Planned {
    /// Nothing asks the target for a layout.
    Nothing,
    Plan(LayoutPlan),
    /// The layout is skipped and the rest of the target is written: why.
    Skipped(String),
}

/// The plan of `install`, with the warnings it brings. The reason, when the target is refused.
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

/// Whether the layouts and hotkeys write anything in `install`. A plan that is refused counts:
/// staging says why.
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

/// What staging the layouts in a target's own files left.
pub(super) struct LaidOut {
    pub own: Vec<OpenFile>,
    pub warnings: Vec<String>,
    pub changes: Vec<Change>,
}

/// The change each of `unplugged` is, in the files of `game` when they are a game's.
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

/// Stages the layouts and hotkeys of `plan` in `own`, the files the entries staged, whose keys and
/// values are `pins`. The reason,
/// when the adapter refuses.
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

/// The native ids of the games whose layouts differ from their system's, among those `adapter`
/// takes, once each, in order.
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

/// Stages the selection of game `id`'s layout in its settings files.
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

/// The text each of `files` holds, by path, before the layouts are staged in them.
pub(super) fn texts<'a>(files: impl Iterator<Item = &'a OpenFile>) -> Vec<(PathBuf, String)> {
    files
        .map(|file| (file.path.clone(), file.codec.render().to_owned()))
        .collect()
}

/// The paths of `files` that are not in `before` or hold other text than they did: what the
/// layouts wrote.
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
