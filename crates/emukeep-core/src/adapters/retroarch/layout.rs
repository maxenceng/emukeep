//! RetroArch's controller layout: the `input_player<N>_*` bindings of the RetroPad, the pad each
//! player uses, and the hotkeys, with button numbers as RetroArch's SDL2 joypad driver reads them.

use std::path::PathBuf;

use super::RetroArchAdapter;
use super::names::CONFIG;
use crate::adapters::adapter::{AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::player_slot::{self, Axis, PlayerSlot, Source, Stick};
use crate::intent::Value;
use crate::layout::{Element, Hotkey, HotkeySet, LayoutPlan, ResolvedLayout};

/// The system RetroArch renders a layout of.
pub(super) const SYSTEM: &str = "retropad";

/// The joypad driver whose button numbers these are.
const DRIVER: &str = "sdl2";

/// The most players the layout is written for.
const PLAYERS: usize = 4;

/// The controls that are one button and the name RetroArch gives them.
const BUTTONS: &[(&str, &str)] = &[
    ("a", "a"),
    ("b", "b"),
    ("x", "x"),
    ("y", "y"),
    ("l", "l"),
    ("r", "r"),
    ("l2", "l2"),
    ("r2", "r2"),
    ("l3", "l3"),
    ("r3", "r3"),
    ("select", "select"),
    ("start", "start"),
    ("dpad_up", "up"),
    ("dpad_down", "down"),
    ("dpad_left", "left"),
    ("dpad_right", "right"),
];

/// The sticks, and the names of the four axis keys of each: x plus and minus, y plus and minus.
const STICKS: &[(&str, [&str; 4])] = &[
    (
        "left_stick",
        ["l_x_plus", "l_x_minus", "l_y_plus", "l_y_minus"],
    ),
    (
        "right_stick",
        ["r_x_plus", "r_x_minus", "r_y_plus", "r_y_minus"],
    ),
];

/// The hotkeys and the names RetroArch gives them.
const HOTKEYS: &[(Hotkey, &str)] = &[
    (Hotkey::Quit, "exit_emulator"),
    (Hotkey::Menu, "menu_toggle"),
    (Hotkey::SaveState, "save_state"),
    (Hotkey::LoadState, "load_state"),
    (Hotkey::NextSlot, "state_slot_increase"),
    (Hotkey::PreviousSlot, "state_slot_decrease"),
    (Hotkey::FastForward, "toggle_fast_forward"),
];

/// The keys the layout of player `n` writes, in the three forms RetroArch binds one input: a
/// keyboard key, a button and an axis.
pub(super) fn player_keys(n: usize) -> Vec<String> {
    let mut names: Vec<String> = BUTTONS.iter().map(|(_, key)| (*key).to_owned()).collect();
    names.extend(STICKS.iter().flat_map(|(_, keys)| keys.map(str::to_owned)));
    let mut keys: Vec<String> = names
        .iter()
        .flat_map(|name| {
            ["", "_btn", "_axis"].map(|suffix| format!("input_player{n}_{name}{suffix}"))
        })
        .collect();
    keys.push(format!("input_player{n}_joypad_index"));
    keys
}

/// The keys the hotkeys write.
pub(super) fn hotkey_keys() -> Vec<String> {
    let mut keys = vec!["input_enable_hotkey_btn".to_owned()];
    for (_, name) in HOTKEYS {
        keys.push(format!("input_{name}_btn"));
        keys.push(format!("input_{name}_axis"));
    }
    keys
}

/// The player count a plan is written for.
pub(super) const fn players() -> usize {
    PLAYERS
}

/// The value of a `_btn` key for `source`, and of the `_axis` one.
fn forms(source: Source) -> (String, String) {
    let nul = || "nul".to_owned();
    match source {
        Source::Button(button) => (button.to_string(), nul()),
        Source::Half { axis, positive } => (nul(), axis_text(axis, positive)),
        Source::Whole(Stick::Left) => ("7".to_owned(), nul()),
        Source::Whole(Stick::Right) => ("8".to_owned(), nul()),
    }
}

fn axis_text(axis: Axis, positive: bool) -> String {
    format!("{}{}", if positive { '+' } else { '-' }, axis.number())
}

/// Sets `key` to the text `value`.
fn put(file: &mut OpenFile, key: &str, value: &str) -> Result<(), AdapterError> {
    player_slot::put_top(file, key, Value::String(value.to_owned()))
}

/// The bindings of one player: what each control is on the pad, and the pad.
fn bind_player(
    file: &mut OpenFile,
    player: &PlayerSlot<'_>,
    layout: &ResolvedLayout,
) -> Result<(), AdapterError> {
    let n = player.slot + 1;
    put(
        file,
        &format!("input_player{n}_joypad_index"),
        &player.sdl_index().to_string(),
    )?;
    let mut bind = |name: &str, source: Option<Source>| -> Result<(), AdapterError> {
        let (button, axis) = source.map_or_else(|| ("nul".to_owned(), "nul".to_owned()), forms);
        put(file, &format!("input_player{n}_{name}_btn"), &button)?;
        put(file, &format!("input_player{n}_{name}_axis"), &axis)?;
        if !layout.keep_keyboard {
            put(file, &format!("input_player{n}_{name}"), "nul")?;
        }
        Ok(())
    };
    for (control, name) in BUTTONS {
        bind(name, layout.controls.get(*control).map(|e| Source::of(*e)))?;
    }
    for (control, names) in STICKS {
        let stick = layout
            .controls
            .get(*control)
            .map(|element| Source::of(*element));
        let (x, y) = match stick {
            Some(Source::Whole(stick)) => Source::stick_axes(stick),
            _ => (Axis::LeftX, Axis::LeftY),
        };
        for (name, (axis, positive)) in
            names
                .iter()
                .zip([(x, true), (x, false), (y, true), (y, false)])
        {
            let source = stick
                .filter(|source| matches!(source, Source::Whole(_)))
                .map(|_| Source::Half { axis, positive });
            bind(name, source)?;
        }
    }
    Ok(())
}

impl RetroArchAdapter {
    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        let mapped = players.iter().any(|player| player.layout(SYSTEM).is_some());
        if !mapped && plan.hotkeys.is_none() {
            return Ok(());
        }
        let path = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let config = player_slot::own(files, &self.name, CONFIG, path, Format::RetroArchCfg)?;
        let driver = config
            .codec
            .get(&player_slot::key_of(config, None, "input_joypad_driver"))?;
        if driver != Some(Value::String(DRIVER.to_owned())) {
            files.warnings.push(format!(
                "`{}` is skipped: its joypad driver is not `{DRIVER}`, whose button numbers the layout is written in; set `input_joypad_driver` to `{DRIVER}` as a native entry",
                self.name
            ));
            return Ok(());
        }
        let mut warnings = Vec::new();
        for player in players.iter().take(PLAYERS) {
            if let Some(layout) = player.layout(SYSTEM) {
                bind_player(config, player, layout)?;
            }
        }
        if let Some(set) = plan.hotkeys.as_ref() {
            hotkeys(config, set, &mut warnings)?;
        }
        files.warnings.extend(warnings);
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
        let setup = self.setup(install)?;
        let config = setup
            .folders
            .config()
            .map_err(|why| self.refused(id, why))?
            .to_path_buf();
        let overrides = overrides_of(&config, id);
        if overrides.is_empty() {
            files.warnings.push(format!(
                "the layout of `{id}` was not written: RetroArch keeps a game's own input in the game's override file of its core, and `{id}` has none yet; the system's layout applies"
            ));
            return Ok(());
        }
        for path in overrides {
            let file =
                player_slot::beside(files, &self.name, "override", &path, Format::RetroArchCfg)?;
            for player in players.iter().take(PLAYERS) {
                if let Some(layout) = player.game_layout(SYSTEM, id) {
                    bind_player(file, player, layout)?;
                }
            }
        }
        Ok(())
    }
}

/// The override files `<core>/<id>.cfg` of `config`, one for each core that has one.
fn overrides_of(config: &std::path::Path, id: &str) -> Vec<PathBuf> {
    let Ok(cores) = std::fs::read_dir(config) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = cores
        .filter_map(Result::ok)
        .map(|core| core.path().join(format!("{id}.cfg")))
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found
}

/// The hotkeys: RetroArch has one button that enables them, and each action is that button and one
/// other input.
fn hotkeys(
    file: &mut OpenFile,
    set: &HotkeySet,
    warnings: &mut Vec<String>,
) -> Result<(), AdapterError> {
    let Some(lead) = set
        .combo(Hotkey::Quit)
        .and_then(|combo| combo.first().copied())
    else {
        return Ok(());
    };
    let (enable, _) = forms(Source::of(lead));
    if enable == "nul" {
        warnings.push(format!(
            "the hotkeys are skipped for RetroArch: its enable button must be a button, and `{}` is not",
            lead.name()
        ));
        return Ok(());
    }
    put(file, "input_enable_hotkey_btn", &enable)?;
    for (hotkey, name) in HOTKEYS {
        let Some(combo) = set.combo(*hotkey) else {
            continue;
        };
        let other = match combo {
            [first, other] if *first == lead => *other,
            // The slot hotkeys move to the d-pad beside the enable button, as EmuDeck has them.
            _ if matches!(hotkey, Hotkey::NextSlot) => Element::DpadRight,
            _ if matches!(hotkey, Hotkey::PreviousSlot) => Element::DpadLeft,
            _ => {
                warnings.push(format!(
                    "the `{}` hotkey is not written for RetroArch: it has one enable button, `{}`, and the action is that button and one other input",
                    hotkey.name(),
                    lead.name()
                ));
                continue;
            }
        };
        let (button, axis) = forms(Source::of(other));
        put(file, &format!("input_{name}_btn"), &button)?;
        put(file, &format!("input_{name}_axis"), &axis)?;
    }
    Ok(())
}
