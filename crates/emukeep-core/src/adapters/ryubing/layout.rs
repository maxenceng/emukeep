//! Ryubing's controller layout: the `input_config` item of each player in `Config.json`, with
//! the button names SDL's labels give, and the same list in the file of a game whose layout is its
//! own.

use super::{CONFIG, RyubingAdapter, unplug};
use crate::adapters::adapter::{
    Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile, Unplugged,
};
use crate::adapters::bindings::ControllerIdForm;
use crate::adapters::codec::Format;
use crate::adapters::player_slot::{self, PlayerSlot, Source, Stick};
use crate::intent::{NativeKey, Value};
use crate::layout::{Element, FaceLabels, LayoutPlan, Motion, ResolvedLayout};

/// The system Ryubing renders a layout of.
pub(super) const SYSTEM: &str = "switch";

/// The most players an emulator is given.
const PLAYERS: usize = 4;

/// Ryubing's name of the button `element` is on a pad whose face buttons are labelled `labels`.
fn button(element: Element, labels: FaceLabels) -> &'static str {
    use crate::layout::Face;
    if let Some(face) = labels.of(element) {
        return match face {
            Face::A => "A",
            Face::B => "B",
            Face::X => "X",
            Face::Y => "Y",
        };
    }
    match Source::of(element) {
        Source::Button(4) => "Minus",
        Source::Button(5) => "Guide",
        Source::Button(6) => "Plus",
        Source::Button(7) | Source::Whole(Stick::Left) => "LeftStick",
        Source::Button(8) | Source::Whole(Stick::Right) => "RightStick",
        Source::Button(9) => "LeftShoulder",
        Source::Button(10) => "RightShoulder",
        Source::Button(11) => "DpadUp",
        Source::Button(12) => "DpadDown",
        Source::Button(13) => "DpadLeft",
        Source::Button(14) => "DpadRight",
        Source::Button(15) => "Misc1",
        Source::Button(16) => "Paddle1",
        Source::Button(17) => "Paddle2",
        Source::Button(18) => "Paddle3",
        Source::Button(19) => "Paddle4",
        Source::Button(20) => "Touchpad",
        Source::Half {
            axis: player_slot::Axis::LeftTrigger,
            ..
        } => "LeftTrigger",
        Source::Half {
            axis: player_slot::Axis::RightTrigger,
            ..
        } => "RightTrigger",
        _ => "Unbound",
    }
}

/// The values of one player's pad: section inside the item, key and value.
fn values(layout: &ResolvedLayout, labels: FaceLabels) -> Vec<(&'static str, &'static str, Value)> {
    let word = |name: &'static str| Value::String(name.to_owned());
    let mut found = Vec::new();
    let mut put = |section: &'static str, key: &'static str, control: &str| {
        let name = layout
            .controls
            .get(control)
            .map_or("Unbound", |element| button(*element, labels));
        found.push((section, key, word(name)));
    };
    for (key, control) in [
        ("button_minus", "minus"),
        ("button_l", "l"),
        ("button_zl", "zl"),
        ("dpad_up", "dpad_up"),
        ("dpad_down", "dpad_down"),
        ("dpad_left", "dpad_left"),
        ("dpad_right", "dpad_right"),
    ] {
        put("left_joycon", key, control);
    }
    for (key, control) in [
        ("button_plus", "plus"),
        ("button_r", "r"),
        ("button_zr", "zr"),
        ("button_a", "a"),
        ("button_b", "b"),
        ("button_x", "x"),
        ("button_y", "y"),
    ] {
        put("right_joycon", key, control);
    }
    put("left_joycon_stick", "stick_button", "left_stick_click");
    put("right_joycon_stick", "stick_button", "right_stick_click");
    for (section, control) in [
        ("left_joycon_stick", "left_stick"),
        ("right_joycon_stick", "right_stick"),
    ] {
        let side = match layout.controls.get(control) {
            Some(Element::RightStick) => "Right",
            _ => "Left",
        };
        found.push((section, "joystick", word(side)));
    }
    found
}

/// What a new item starts with, which an item the file has is not given again.
const NEW: &[(&str, &str, NewValue)] = &[
    ("", "version", NewValue::Int(1)),
    ("", "deadzone_left", NewValue::Float(0.1)),
    ("", "deadzone_right", NewValue::Float(0.1)),
    ("", "range_left", NewValue::Int(1)),
    ("", "range_right", NewValue::Int(1)),
    ("", "trigger_threshold", NewValue::Float(0.5)),
    ("motion", "motion_backend", NewValue::Text("GamepadDriver")),
    ("motion", "sensitivity", NewValue::Int(100)),
    ("motion", "gyro_deadzone", NewValue::Int(1)),
    ("motion", "enable_motion", NewValue::Bool(true)),
    ("rumble", "strong_rumble", NewValue::Int(1)),
    ("rumble", "weak_rumble", NewValue::Int(1)),
    ("rumble", "enable_rumble", NewValue::Bool(false)),
    ("left_joycon_stick", "invert_stick_x", NewValue::Bool(false)),
    ("left_joycon_stick", "invert_stick_y", NewValue::Bool(false)),
    ("left_joycon_stick", "rotate90_cw", NewValue::Bool(false)),
    (
        "right_joycon_stick",
        "invert_stick_x",
        NewValue::Bool(false),
    ),
    (
        "right_joycon_stick",
        "invert_stick_y",
        NewValue::Bool(false),
    ),
    ("right_joycon_stick", "rotate90_cw", NewValue::Bool(false)),
    ("left_joycon", "button_sl", NewValue::Text("Unbound")),
    ("left_joycon", "button_sr", NewValue::Text("Unbound")),
    ("right_joycon", "button_sl", NewValue::Text("Unbound")),
    ("right_joycon", "button_sr", NewValue::Text("Unbound")),
];

enum NewValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(&'static str),
}

impl NewValue {
    fn value(&self) -> Value {
        match self {
            Self::Int(n) => Value::Integer(*n),
            Self::Float(n) => Value::Float(*n),
            Self::Bool(b) => Value::Boolean(*b),
            Self::Text(text) => Value::String((*text).to_owned()),
        }
    }
}

/// The values of an item's `motion` that `motion` writes: none to leave them as they are. A DSU
/// server is the one EmuDeck's `GyroDSU` serves the Deck's gyro on, slot 0 at 127.0.0.1:26760.
fn motion_values(motion: Option<Motion>) -> Vec<(&'static str, Value)> {
    let backend = |name: &str| ("motion_backend", Value::String(name.to_owned()));
    match motion {
        None => Vec::new(),
        Some(Motion::Pad) => vec![
            backend("GamepadDriver"),
            ("enable_motion", Value::Boolean(true)),
        ],
        Some(Motion::Dsu) => vec![
            backend("CemuHook"),
            ("dsu_server_host", Value::String("127.0.0.1".to_owned())),
            ("dsu_server_port", Value::Integer(26760)),
            ("slot", Value::Integer(0)),
            ("alt_slot", Value::Integer(0)),
            ("mirror_input", Value::Boolean(false)),
            ("enable_motion", Value::Boolean(true)),
        ],
        Some(Motion::Off) => vec![("enable_motion", Value::Boolean(false))],
    }
}

/// Whether item `index` of `input_config` is a pad's: its `backend` is one of the gamepad ones.
pub(super) fn is_gamepad(file: &OpenFile, index: usize) -> Result<bool, AdapterError> {
    let key = NativeKey::new(CONFIG, Some(&format!("input_config/{index}")), "backend");
    Ok(matches!(
        file.codec.get(&key)?,
        Some(Value::String(backend)) if backend.starts_with("Gamepad")
    ))
}

/// The index of the item of `player` in `input_config`, when the list has one; `Ok(None)` when it
/// has not.
pub(super) fn item_of(file: &OpenFile, names: &[&str]) -> Result<Option<usize>, AdapterError> {
    for index in 0..32 {
        let key = NativeKey::new(
            "Config.json",
            Some(&format!("input_config/{index}")),
            "player_index",
        );
        match file.codec.get(&key) {
            Ok(Some(Value::String(found))) if names.contains(&found.as_str()) => {
                return Ok(Some(index));
            }
            Ok(_) => {}
            Err(_) => return Ok(None),
        }
    }
    Ok(None)
}

/// The number of items of `input_config`.
fn items(file: &OpenFile) -> usize {
    (0..32)
        .take_while(|index| {
            let key = NativeKey::new(
                "Config.json",
                Some(&format!("input_config/{index}")),
                "player_index",
            );
            file.codec.get(&key).is_ok()
        })
        .count()
}

impl RyubingAdapter {
    /// One player's item of `input_config` in `file`.
    fn player(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        player: &PlayerSlot<'_>,
        layout: &ResolvedLayout,
        file: &mut OpenFile,
    ) -> Result<bool, AdapterError> {
        let Some(id) = player_slot::pad_id(self, install, plan, player) else {
            return Ok(false);
        };
        let handheld = player.handheld;
        let index_name = if handheld {
            "Handheld".to_owned()
        } else {
            format!("Player{}", player.slot + 1)
        };
        let names = if player.slot == 0 {
            vec!["Player1", "Handheld"]
        } else {
            vec![index_name.as_str()]
        };
        let index = match item_of(file, &names)? {
            // A pad's item keeps the settings it has; a keyboard's has none of a pad's, which
            // Ryubing needs (a stick with no range is dead, an item with no motion is refused),
            // so it is given what a new one starts with.
            Some(index) if is_gamepad(file, index)? => index,
            Some(index) => {
                for (section, key, new) in NEW {
                    set(file, index, section, key, new.value())?;
                }
                index
            }
            None => {
                file.codec.push_object("input_config")?;
                let index = items(file) - 1;
                for (section, key, new) in NEW {
                    set(file, index, section, key, new.value())?;
                }
                index
            }
        };
        let backend = match self.id_rules(install).map(|rules| rules.controller) {
            Ok(ControllerIdForm::RyubingSdl2) => "GamepadSDL2",
            _ => "GamepadSDL3",
        };
        let labels = player
            .pad
            .and_then(|pad| pad.labels)
            .unwrap_or(FaceLabels::XBOX);
        set(
            file,
            index,
            "",
            "backend",
            Value::String(backend.to_owned()),
        )?;
        set(file, index, "", "id", Value::String(id))?;
        let kind = if handheld {
            "Handheld"
        } else {
            "ProController"
        };
        set(
            file,
            index,
            "",
            "controller_type",
            Value::String(kind.to_owned()),
        )?;
        set(file, index, "", "player_index", Value::String(index_name))?;
        for (section, key, value) in values(layout, labels) {
            set(file, index, section, key, value)?;
        }
        for (key, value) in motion_values(layout.motion) {
            set(file, index, "motion", key, value)?;
        }
        Ok(true)
    }

    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        if !players.iter().any(|player| player.layout(SYSTEM).is_some()) {
            return Ok(());
        }
        let path = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let file = player_slot::own(files, &self.name, CONFIG, path, Format::Json)?;
        let mut warnings = Vec::new();
        for player in players.iter().take(PLAYERS) {
            let Some(layout) = player.layout(SYSTEM) else {
                continue;
            };
            if !self.player(install, plan, player, layout, file)? {
                warnings.push(format!(
                    "the Switch layout of {} is skipped for player {}: no id for the pad",
                    self.name,
                    player.slot + 1
                ));
            }
        }
        let mut unplugged = Vec::new();
        for &slot in player_slot::absent(plan, SYSTEM) {
            if unplug::player(file, slot)? {
                unplugged.push(Unplugged::new(slot, SYSTEM));
            }
        }
        files.unplugged.extend(unplugged);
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
        let path = self.game_file(install, id, CONFIG)?;
        let file =
            player_slot::settings_with(files, &path, || self.open_game(install, id, CONFIG))?;
        let key = NativeKey::new(CONFIG, None, "use_input_global_config");
        file.codec.set(&key, &Value::Boolean(false))?;
        let mut warnings = Vec::new();
        for player in players.iter().take(PLAYERS) {
            let Some(layout) = player.game_layout(SYSTEM, id) else {
                continue;
            };
            if !self.player(install, plan, player, layout, file)? {
                warnings.push(format!(
                    "the layout of `{id}` is skipped for player {}: no id for the pad",
                    player.slot + 1
                ));
            }
        }
        let mut unplugged = Vec::new();
        for &slot in player_slot::absent_in_game(plan, SYSTEM, id) {
            if unplug::player(file, slot)? {
                unplugged.push(Unplugged::new(slot, SYSTEM));
            }
        }
        files.unplugged.extend(unplugged);
        files.warnings.extend(warnings);
        Ok(())
    }
}

/// Sets `key` of `section` of item `index` of `input_config`.
fn set(
    file: &mut OpenFile,
    index: usize,
    section: &str,
    key: &str,
    value: Value,
) -> Result<(), AdapterError> {
    let path = if section.is_empty() {
        format!("input_config/{index}")
    } else {
        format!("input_config/{index}/{section}")
    };
    file.codec
        .set(&NativeKey::new(CONFIG, Some(&path), key), &value)?;
    Ok(())
}
