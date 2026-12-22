//! Azahar's controller layout: the bindings of the input profile `qt-config.ini` has selected, as
//! SDL2's game controller numbers them. Azahar has no per-game input, so a game's layout is
//! warned about and the system's is used.

use super::{AzaharAdapter, CONFIG};
use crate::adapters::adapter::{AdapterError, GameFiles, GlobalFiles, Install};
use crate::adapters::codec::Format;
use crate::adapters::player_slot::{self, Source, Stick};
use crate::intent::Value;
use crate::layout::{Element, LayoutPlan, Motion};

/// The system Azahar renders a layout of.
pub(super) const SYSTEM: &str = "3ds";

/// The controls that are one button and the key each is.
const BUTTONS: [(&str, &str); 14] = [
    ("a", "button_a"),
    ("b", "button_b"),
    ("x", "button_x"),
    ("y", "button_y"),
    ("l", "button_l"),
    ("r", "button_r"),
    ("zl", "button_zl"),
    ("zr", "button_zr"),
    ("start", "button_start"),
    ("select", "button_select"),
    ("home", "button_home"),
    ("dpad_up", "button_up"),
    ("dpad_down", "button_down"),
    ("dpad_left", "button_left"),
];

/// The d-pad's last direction, which does not fit the table above's length.
const RIGHT: (&str, &str) = ("dpad_right", "button_right");

/// The deadzone of a stick, as Azahar's own defaults have it.
const DEADZONE: &str = "0.100000";

/// The `<device>` part of a binding: `engine:sdl,guid:<guid>,port:<n>`.
fn device(id: &str) -> String {
    format!("engine:sdl,{id}")
}

/// What a button control bound to `element` is, on the device.
fn button(device: &str, element: Element) -> String {
    match Source::of(element) {
        Source::Button(n) => format!("button:{n},{device}"),
        Source::Half { axis, positive } => {
            let direction = if positive { '+' } else { '-' };
            format!(
                "axis:{},direction:{direction},{device},threshold:0.5",
                axis.number()
            )
        }
        Source::Whole(Stick::Left) => format!("button:7,{device}"),
        Source::Whole(Stick::Right) => format!("button:8,{device}"),
    }
}

/// What a stick control bound to the whole stick `element` is.
fn stick(device: &str, element: Element) -> Option<String> {
    let Source::Whole(stick) = Source::of(element) else {
        return None;
    };
    let (x, y) = Source::stick_axes(stick);
    Some(format!(
        "axis_x:{},axis_y:{},deadzone:{DEADZONE},{device}",
        x.number(),
        y.number()
    ))
}

/// Azahar's motion device for `motion`: the pad's sensors through SDL, the DSU server its
/// `udp_input_*` settings name (EmuDeck's `GyroDSU`), or its own default, which tilts with the
/// mouse and reads no sensor. `None` leaves the device as it is.
fn motion_device(device: &str, motion: Option<Motion>) -> Option<String> {
    Some(match motion? {
        Motion::Pad => device.to_owned(),
        Motion::Dsu => "engine:cemuhookudp".to_owned(),
        Motion::Off => {
            "engine:motion_emu,update_period:100,sensitivity:0.01,tilt_clamp:90.0".to_owned()
        }
    })
}

impl AzaharAdapter {
    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        let Some(first) = players.first() else {
            return Ok(());
        };
        let Some(layout) = first.layout(SYSTEM) else {
            return Ok(());
        };
        for player in players
            .iter()
            .skip(1)
            .filter(|player| player.layout(SYSTEM).is_some())
        {
            files.warnings.push(format!(
                "player {} of the 3DS layout is not written for {}: the 3DS has one player",
                player.slot + 1,
                self.name
            ));
        }
        let Some(id) = player_slot::pad_id(self, install, plan, first) else {
            files.warnings.push(format!(
                "the 3DS layout of {} is skipped: no id for the pad of player 1",
                self.name
            ));
            return Ok(());
        };
        let device = device(&id);
        let path = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let config = player_slot::own(files, &self.name, CONFIG, path, Format::QtIni)?;
        // The profile the emulator uses is the one `profile` selects, counted from 0.
        let selected =
            match config
                .codec
                .get(&player_slot::key_of(config, Some("Controls"), "profile"))?
            {
                Some(Value::Integer(n)) => n,
                _ => 0,
            };
        let profile = |key: &str| format!("profiles\\{}\\{key}", selected + 1);
        for (control, key) in BUTTONS.iter().chain([&RIGHT]) {
            if let Some(element) = layout.controls.get(*control) {
                let value = Value::String(button(&device, *element));
                player_slot::put(config, "Controls", &profile(key), value)?;
            }
        }
        for (control, key) in [("circle_pad", "circle_pad"), ("c_stick", "c_stick")] {
            if let Some(value) = layout
                .controls
                .get(control)
                .and_then(|element| stick(&device, *element))
            {
                player_slot::put(config, "Controls", &profile(key), Value::String(value))?;
            }
        }
        if let Some(value) = motion_device(&device, layout.motion) {
            player_slot::put(
                config,
                "Controls",
                &profile("motion_device"),
                Value::String(value),
            )?;
        }
        Ok(())
    }

    pub(super) fn stage_layout_game(
        &self,
        _install: &Install,
        id: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        if players
            .iter()
            .any(|player| player.game_layout(SYSTEM, id).is_some())
        {
            files.warnings.push(format!(
                "the layout of `{id}` is not written for {}: Azahar has no per-game input, so the layout of the system is used",
                self.name
            ));
        }
        Ok(())
    }
}
