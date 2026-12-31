//! DuckStation's controller layout: the bindings of `[PadN]`, the `[Hotkeys]`, and the input profile a
//! game with a layout of its own selects.

use super::keys::BINDINGS;
use super::{CONFIG, DuckstationAdapter, GAME_FILE};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::player_slot;
use crate::adapters::player_slot::sdl_ini::{self, PadKind};
use crate::adapters::player_slot::sdl_unplug::unplug;
use crate::intent::Value;
use crate::layout::{Hotkey, LayoutPlan};

/// The system DuckStation renders a layout of.
pub(super) const SYSTEM: &str = "ps1";

/// The input profile a game's layout is written as.
fn profile_name(id: &str) -> String {
    format!("emukeep-{SYSTEM}-{id}")
}

/// How `[Hotkeys]` names each action of the set.
const HOTKEYS: &[(Hotkey, &str)] = &[
    (Hotkey::Quit, "PowerOff"),
    (Hotkey::Menu, "OpenPauseMenu"),
    (Hotkey::SaveState, "SaveSelectedSaveState"),
    (Hotkey::LoadState, "LoadSelectedSaveState"),
    (Hotkey::NextSlot, "SelectNextSaveStateSlot"),
    (Hotkey::PreviousSlot, "SelectPreviousSaveStateSlot"),
    (Hotkey::FastForward, "ToggleFastForward"),
];

const KIND: PadKind = PadKind {
    pad_type: "AnalogController",
    buttons: sdl_ini::PLAYSTATION_BUTTONS,
    hotkeys: HOTKEYS,
};

impl DuckstationAdapter {
    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        let has_layout = players.iter().any(|player| player.layout(SYSTEM).is_some());
        let hotkeys = plan.hotkeys.as_ref();
        if !has_layout && hotkeys.is_none() {
            return Ok(());
        }
        let path = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let pins = files.pins.clone();
        let config = player_slot::own(files, &self.name, CONFIG, path, Format::Ini)?;
        sources(config)?;
        for player in &players {
            if let Some(layout) = player.layout(SYSTEM) {
                let typed = !sdl_ini::is_pinned(&pins, CONFIG, player.slot);
                sdl_ini::pad(config, player, layout, &KIND, typed)?;
            }
        }
        if let (Some(set), Some(first)) = (hotkeys, players.first()) {
            let keep = players
                .iter()
                .find_map(|player| player.layout(SYSTEM))
                .is_some_and(|layout| layout.keep_keyboard);
            sdl_ini::hotkeys(config, first, set, keep, &KIND)?;
        }
        let absent = player_slot::absent(plan, SYSTEM);
        let (unplugged, not) = player_slot::unplug_each(absent, &self.name, SYSTEM, |slot| {
            Ok(!sdl_ini::is_pinned(&pins, CONFIG, slot) && unplug(config, slot, &KIND, BINDINGS)?)
        });
        files.unplugged.extend(unplugged);
        files.warnings.extend(not);
        Ok(())
    }

    pub(super) fn stage_layout_game(
        &self,
        install: &Install,
        id: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        if !players
            .iter()
            .any(|player| player.game_layout(SYSTEM, id).is_some())
        {
            return Ok(());
        }
        let folders = self
            .location(install)
            .ok_or(super::Unsupported {
                what: "per-game files of an install that is gone",
            })?
            .folders()?;
        let name = profile_name(id);
        let profile_path = folders.input_profiles.join(format!("{name}.ini"));
        let pins = files.pins.clone();
        let profile = player_slot::beside(
            files,
            &self.name,
            "input profile",
            &profile_path,
            Format::Ini,
        )?;
        for player in &players {
            if let Some(layout) = player.game_layout(SYSTEM, id) {
                let typed = !sdl_ini::is_pinned(&pins, CONFIG, player.slot);
                sdl_ini::pad(profile, player, layout, &KIND, typed)?;
            }
        }
        if let (Some(set), Some(first)) = (plan.hotkeys.as_ref(), players.first()) {
            let keep = first
                .game_layout(SYSTEM, id)
                .is_some_and(|layout| layout.keep_keyboard);
            sdl_ini::hotkeys(profile, first, set, keep, &KIND)?;
        }
        sdl_ini::pinned_types(profile, &pins, CONFIG)?;
        let absent = player_slot::absent_in_game(plan, SYSTEM, id);
        let (unplugged, not) = player_slot::unplug_each(absent, &self.name, SYSTEM, |slot| {
            Ok(!sdl_ini::is_pinned(&pins, CONFIG, slot) && unplug(profile, slot, &KIND, BINDINGS)?)
        });
        files.unplugged.extend(unplugged);
        files.warnings.extend(not);
        let game = self.game_file(install, id, GAME_FILE)?;
        let settings = player_slot::beside(files, &self.name, GAME_FILE, &game, Format::Ini)?;
        player_slot::put(
            settings,
            "ControllerPorts",
            "InputProfileName",
            Value::String(name),
        )?;
        Ok(())
    }
}

/// Turns the SDL input source on, which every binding needs.
fn sources(file: &mut OpenFile) -> Result<(), AdapterError> {
    for key in ["SDL", "SDLControllerEnhancedMode"] {
        player_slot::put(file, "InputSources", key, Value::Boolean(true))?;
    }
    Ok(())
}
