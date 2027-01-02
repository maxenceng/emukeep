use super::mapping::{self, Raw};
use super::unplug;
use super::{CONFIG, EdenAdapter};
use crate::adapters::adapter::{AdapterError, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::player_slot::{self, PlayerSlot};
use crate::intent::Value;
use crate::layout::{Hotkey, LayoutPlan, Motion, ResolvedLayout};

pub(super) const SYSTEM: &str = "switch";

pub(super) const BUTTONS: [(&str, &str); 17] = [
    ("a", "button_a"),
    ("b", "button_b"),
    ("x", "button_x"),
    ("y", "button_y"),
    ("l", "button_l"),
    ("r", "button_r"),
    ("zl", "button_zl"),
    ("zr", "button_zr"),
    ("plus", "button_plus"),
    ("minus", "button_minus"),
    ("home", "button_home"),
    ("dpad_up", "button_dup"),
    ("dpad_down", "button_ddown"),
    ("dpad_left", "button_dleft"),
    ("dpad_right", "button_dright"),
    ("left_stick_click", "button_lstick"),
    ("right_stick_click", "button_rstick"),
];

pub(super) const EXIT: &str = "Shortcuts\\Main%20Window\\Exit%20Eden\\Controller_KeySeq";

fn shortcut_name(control: &str) -> Option<&'static str> {
    Some(match control {
        "a" => "A",
        "b" => "B",
        "x" => "X",
        "y" => "Y",
        "l" => "L",
        "r" => "R",
        "zl" => "ZL",
        "zr" => "ZR",
        "plus" => "Plus",
        "minus" => "Minus",
        "home" => "Home",
        "left_stick_click" => "Left_Stick",
        "right_stick_click" => "Right_Stick",
        _ => return None,
    })
}

pub(super) fn profile_name(id: &str, slot: usize) -> String {
    match slot {
        0 => format!("emukeep-{SYSTEM}-{id}"),
        _ => format!("emukeep-{SYSTEM}-{id}-{}", slot + 1),
    }
}

pub(super) struct Device(String);

impl Device {
    fn of(id: &str) -> Option<Self> {
        let guid = id.split(',').find_map(|part| part.strip_prefix("guid:"))?;
        let port = id.split(',').find_map(|part| part.strip_prefix("port:"))?;
        Some(Self(format!("engine:sdl,port:{port},guid:{guid}")))
    }

    fn button(&self, raw: Raw) -> String {
        let device = &self.0;
        match raw {
            Raw::Button(n) => format!("{device},button:{n}"),
            Raw::Hat { hat, direction } => format!("{device},direction:{direction},hat:{hat}"),
            Raw::Axis { axis, positive } => {
                let invert = if positive { '+' } else { '-' };
                let (port, guid) = self
                    .0
                    .split_once(",guid:")
                    .map_or(("", ""), |(a, b)| (a, b));
                let port = port.trim_start_matches("engine:sdl,");
                format!(
                    "engine:sdl,invert:{invert},{port},guid:{guid},axis:{axis},threshold:0.500000"
                )
            }
        }
    }

    fn stick(&self, x: u32, y: u32) -> String {
        format!(
            "{},axis_x:{x},offset_x:-0.000000,axis_y:{y},offset_y:0.000000,invert_x:+,invert_y:+,deadzone:0.150000",
            self.0
        )
    }

    fn motion(&self) -> String {
        format!("{},motion:0", self.0)
    }
}

const DSU_MOTION: &str =
    "engine:cemuhookudp,guid:0000000000000000000000007f000001,port:26760,pad:0,motion:0";

fn motion_value(device: &Device, motion: Option<Motion>) -> Option<Option<String>> {
    match motion? {
        Motion::Pad => Some(Some(device.motion())),
        Motion::Dsu => Some(Some(DSU_MOTION.to_owned())),
        Motion::Off => Some(None),
    }
}

impl EdenAdapter {
    pub(super) fn bindings(
        &self,
        player: &PlayerSlot<'_>,
        device: &Device,
        mapping: &str,
        layout: &ResolvedLayout,
    ) -> Vec<(String, Option<String>)> {
        let mut found: Vec<(String, Option<String>)> = Vec::new();
        for (control, key) in BUTTONS {
            if let Some(raw) = layout
                .controls
                .get(control)
                .and_then(|element| mapping::raw(mapping, *element))
            {
                found.push((key.to_owned(), Some(device.button(raw))));
            }
        }
        for (control, key) in [("left_stick", "lstick"), ("right_stick", "rstick")] {
            let axes = layout
                .controls
                .get(control)
                .and_then(|element| mapping::stick_axes(mapping, *element));
            if let Some((x, y)) = axes {
                found.push((key.to_owned(), Some(device.stick(x, y))));
            }
        }
        if let Some(value) = motion_value(device, layout.motion) {
            found.push(("motionleft".to_owned(), value.clone()));
            found.push(("motionright".to_owned(), value));
        }
        found.push(("connected".to_owned(), Some("true".to_owned())));
        found.push(("vibration_enabled".to_owned(), Some("true".to_owned())));
        found.push((
            "type".to_owned(),
            Some(if player.handheld { "4" } else { "0" }.to_owned()),
        ));
        found
    }

    pub(super) fn device_of(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        player: &PlayerSlot<'_>,
    ) -> Result<Option<(Device, String)>, AdapterError> {
        let Some(id) = player_slot::pad_id(self, install, plan, player) else {
            return Ok(None);
        };
        let pad = player.pad.ok_or_else(|| AdapterError::FileRefused {
            target: self.name.clone(),
            file: CONFIG.to_owned(),
            reason: format!(
                "the pad of player {} is not among the connected ones",
                player.slot + 1
            ),
        })?;
        let Some(mapping) = pad.mapping.clone() else {
            return Err(AdapterError::FileRefused {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
                reason: format!(
                    "SDL has no mapping for `{}`, so its raw joystick numbers are not known: Eden binds the joystick, and the layout of a pad with no mapping is refused",
                    pad.name
                ),
            });
        };
        Ok(Device::of(&id).map(|device| (device, mapping)))
    }

    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        let wants = players.iter().any(|player| player.layout(SYSTEM).is_some());
        let quit = plan
            .hotkeys
            .as_ref()
            .and_then(|set| set.combo(Hotkey::Quit));
        if !wants && quit.is_none() {
            return Ok(());
        }
        let path = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let config = player_slot::own(files, &self.name, CONFIG, path, Format::QtIni)?;
        let mut mouse = false;
        for player in &players {
            let Some(layout) = player.layout(SYSTEM) else {
                continue;
            };
            let Some((device, mapping)) = self.device_of(install, plan, player)? else {
                continue;
            };
            mouse |= layout.keep_keyboard;
            for (key, value) in self.bindings(player, &device, &mapping, layout) {
                let key = format!("player_{}_{key}", player.slot);
                player_slot::put_or_remove(config, "Controls", &key, value.as_deref().map(scalar))?;
            }
        }
        if wants {
            player_slot::put(config, "Controls", "mouse_panning", Value::Boolean(mouse))?;
        }
        let absent = player_slot::absent(plan, SYSTEM);
        let (unplugged, not) = player_slot::unplug_each(absent, &self.name, SYSTEM, |slot| {
            unplug::config(config, slot)
        });
        if let Some(combo) = quit {
            let warning = self.quit_shortcut(config, &players, combo)?;
            files.warnings.extend(warning);
        }
        files.unplugged.extend(unplugged);
        files.warnings.extend(not);
        Ok(())
    }

    fn quit_shortcut(
        &self,
        config: &mut OpenFile,
        players: &[PlayerSlot<'_>],
        combo: &[crate::layout::Element],
    ) -> Result<Option<String>, AdapterError> {
        let Some(layout) = players.first().and_then(|player| player.layout(SYSTEM)) else {
            return Ok(Some(format!(
                "the quit hotkey is not written for {}: its shortcut is a sequence of Switch buttons, which only a `[layout.switch]` says the elements are",
                self.name
            )));
        };
        let mut names = Vec::new();
        for element in combo {
            let control = layout
                .controls
                .iter()
                .find(|(control, mapped)| **mapped == *element && shortcut_name(control).is_some());
            let Some((control, _)) = control else {
                return Ok(Some(format!(
                    "the quit hotkey is not written for {}: `{}` is not a button of the Switch layout",
                    self.name,
                    element.name()
                )));
            };
            names.push(shortcut_name(control).unwrap_or_default());
        }
        player_slot::put(config, "UI", EXIT, Value::String(names.join("+")))?;
        Ok(None)
    }
}

pub(super) fn scalar(text: &str) -> Value {
    match text {
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        other => other
            .parse::<i64>()
            .map_or_else(|_| Value::String(other.to_owned()), Value::Integer),
    }
}
