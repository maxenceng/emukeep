//! Eden's controller layout: `player_N_*` of `qt-config.ini`, with the joystick numbers of the
//! pad's own SDL mapping, and the input profile a game with a layout of its own selects.

use super::mapping::{self, Raw};
use super::unplug;
use super::{CONFIG, EdenAdapter, GAME_FILE};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::player_slot::{self, PlayerSlot};
use crate::intent::Value;
use crate::layout::{Hotkey, LayoutPlan, Motion, ResolvedLayout};

/// The system Eden renders a layout of.
pub(super) const SYSTEM: &str = "switch";

/// The controls that are one button and the key each is.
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

/// The shortcut that exits Eden, and the sequence of controller buttons that runs it.
pub(super) const EXIT: &str = "Shortcuts\\Main%20Window\\Exit%20Eden\\Controller_KeySeq";

/// Eden's name of the Switch button a control is, in a controller shortcut.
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

/// The profile a game's layout is written as.
fn profile_name(id: &str) -> String {
    format!("emukeep-{SYSTEM}-{id}")
}

/// What identifies the pad in a binding: `engine:sdl,port:<n>,guid:<guid>`.
struct Device(String);

impl Device {
    /// From the id Eden writes for the pad, `guid:<guid>,port:<n>`.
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

    /// The motion of the pad's own sensors.
    fn motion(&self) -> String {
        format!("{},motion:0", self.0)
    }
}

/// The motion of slot 0 of the DSU server at 127.0.0.1:26760, as EmuDeck writes it for `GyroDSU`
/// (the guid is the server's address).
const DSU_MOTION: &str =
    "engine:cemuhookudp,guid:0000000000000000000000007f000001,port:26760,pad:0,motion:0";

/// The value both motion keys of a player get for `motion`: `None` to leave them as they are,
/// `Some(None)` to remove them, which turns motion off as Eden then reads its keyboard default.
fn motion_value(device: &Device, motion: Option<Motion>) -> Option<Option<String>> {
    match motion? {
        Motion::Pad => Some(Some(device.motion())),
        Motion::Dsu => Some(Some(DSU_MOTION.to_owned())),
        Motion::Off => Some(None),
    }
}

impl EdenAdapter {
    /// The `player_N_*` values of one player: key and value, not yet prefixed.
    fn bindings(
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
        // The Handheld controller when the plan says the player is handheld, else the Pro
        // Controller.
        found.push((
            "type".to_owned(),
            Some(if player.handheld { "4" } else { "0" }.to_owned()),
        ));
        found
    }

    /// The device and mapping of the pad of `player`, or the reason the pad is refused.
    fn device_of(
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

    /// Writes the controller shortcut that exits Eden: the combo as the Switch buttons the first
    /// player's layout makes of its elements.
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

    pub(super) fn stage_layout_game(
        &self,
        install: &Install,
        id: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        let name = profile_name(id);
        let location = self.location(install).ok_or(crate::adapters::Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        let profile_path = location
            .config()
            .parent()
            .map(|dir| dir.join("input").join(format!("{name}.ini")))
            .ok_or(crate::adapters::Unsupported {
                what: "an input profile of an install with no config folder",
            })?;
        let players = player_slot::players(plan);
        let mut selected = Vec::new();
        for player in &players {
            let Some(layout) = player.game_layout(SYSTEM, id) else {
                continue;
            };
            let Some((device, mapping)) = self.device_of(install, plan, player)? else {
                continue;
            };
            // One input profile file holds one player's pad.
            let path = if player.slot == 0 {
                profile_path.clone()
            } else {
                profile_path.with_file_name(format!("{name}-{}.ini", player.slot + 1))
            };
            let profile =
                player_slot::beside(files, &self.name, "input profile", &path, Format::QtIni)?;
            for (key, value) in self.bindings(player, &device, &mapping, layout) {
                if key == "connected" || key == "vibration_enabled" {
                    continue;
                }
                player_slot::put_or_remove(
                    profile,
                    "Controls",
                    &key,
                    value.as_deref().map(scalar),
                )?;
            }
            let stem = path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            selected.push((player.slot, stem));
        }
        let absent = player_slot::absent_in_game(plan, SYSTEM, id);
        let (unplugged, not) = player_slot::unplug_each(absent, &self.name, SYSTEM, |slot| {
            if unplug::is_pinned_in_game(&files.own_pins, slot) {
                return Ok(false);
            }
            let settings = self.game_settings_of(install, id, files)?;
            let Some(name) = unplug::game_profile(settings, slot)? else {
                return Ok(false);
            };
            let path = profile_path.with_file_name(format!("{name}.ini"));
            if !unplug::binds_a_pad_in(&self.name, files, &path)? {
                return Ok(false);
            }
            unplug::unplug_in_game(self.game_settings_of(install, id, files)?, slot)?;
            Ok(true)
        });
        files.unplugged.extend(unplugged);
        files.warnings.extend(not);
        if selected.is_empty() {
            return Ok(());
        }
        let pins = files.own_pins.clone();
        let game = self.game_file(install, id, GAME_FILE)?;
        let settings =
            player_slot::settings_with(files, &game, || self.open_game(install, id, GAME_FILE))?;
        let mut not_plugged = Vec::new();
        for (slot, stem) in selected {
            player_slot::put(
                settings,
                "Controls",
                &format!("player_{slot}_profile_name"),
                Value::String(stem),
            )?;
            if unplug::is_pinned_in_game(&pins, slot) {
                continue;
            }
            if let Err(err) = unplug::plug_in_game(settings, slot) {
                not_plugged.push(format!(
                    "player {} of {} is not plugged in in game {id}: {err}",
                    slot + 1,
                    self.name
                ));
            }
        }
        files.warnings.extend(not_plugged);
        Ok(())
    }
}

impl EdenAdapter {
    /// The settings file of game `id` among `files`.
    fn game_settings_of<'a>(
        &self,
        install: &Install,
        id: &str,
        files: &'a mut GameFiles,
    ) -> Result<&'a mut OpenFile, AdapterError> {
        let path = self.game_file(install, id, GAME_FILE)?;
        player_slot::settings_with(files, &path, || self.open_game(install, id, GAME_FILE))
    }
}

/// The value as the Qt file holds it: `true`, `false` and numbers are not strings.
fn scalar(text: &str) -> Value {
    match text {
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        other => other
            .parse::<i64>()
            .map_or_else(|_| Value::String(other.to_owned()), Value::Integer),
    }
}
