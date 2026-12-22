//! Eden's controller layout: `player_N_*` of `qt-config.ini`, with the joystick numbers of the
//! pad's own SDL mapping, and the input profile a game with a layout of its own selects.

use super::mapping::{self, Raw};
use super::{CONFIG, EdenAdapter, GAME_FILE};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::seat::{self, Seat};
use crate::intent::Value;
use crate::layout::{Hotkey, LayoutPlan, ResolvedLayout};

/// The system Eden renders a layout of.
pub(super) const SYSTEM: &str = "switch";

/// The controls that are one button and the key each is.
const BUTTONS: [(&str, &str); 17] = [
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

    fn motion(&self) -> String {
        format!("{},motion:0", self.0)
    }
}

impl EdenAdapter {
    /// The `player_N_*` values of one player: key and value, not yet prefixed.
    fn bindings(
        &self,
        seat: &Seat<'_>,
        device: &Device,
        mapping: &str,
        layout: &ResolvedLayout,
        plan: &LayoutPlan,
    ) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        for (control, key) in BUTTONS {
            if let Some(raw) = layout
                .controls
                .get(control)
                .and_then(|element| mapping::raw(mapping, *element))
            {
                found.push((key.to_owned(), device.button(raw)));
            }
        }
        for (control, key) in [("left_stick", "lstick"), ("right_stick", "rstick")] {
            let axes = layout
                .controls
                .get(control)
                .and_then(|element| mapping::stick_axes(mapping, *element));
            if let Some((x, y)) = axes {
                found.push((key.to_owned(), device.stick(x, y)));
            }
        }
        found.push(("motionleft".to_owned(), device.motion()));
        found.push(("motionright".to_owned(), device.motion()));
        found.push(("connected".to_owned(), "true".to_owned()));
        found.push(("vibration_enabled".to_owned(), "true".to_owned()));
        // The Pro Controller when docked, the Handheld controller only when undocked with the
        // Deck's own pad as player 1.
        let handheld = !plan.docked && seat.slot == 0 && seat.builtin;
        found.push((
            "type".to_owned(),
            if handheld { "4" } else { "0" }.to_owned(),
        ));
        found
    }

    /// The device and mapping of the pad of `seat`, or the reason the pad is refused.
    fn device_of(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        seat: &Seat<'_>,
    ) -> Result<Option<(Device, String)>, AdapterError> {
        let Some(id) = seat::pad_id(self, install, plan, seat) else {
            return Ok(None);
        };
        let pad = seat.pad.expect("a pad has an id");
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
        let seats = seat::seats(plan);
        let wants = seats.iter().any(|seat| seat.layout(SYSTEM).is_some());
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
        let config = seat::own(files, &self.name, CONFIG, path, Format::QtIni)?;
        let mut mouse = false;
        for seat in &seats {
            let Some(layout) = seat.layout(SYSTEM) else {
                continue;
            };
            let Some((device, mapping)) = self.device_of(install, plan, seat)? else {
                continue;
            };
            mouse |= layout.keep_keyboard;
            for (key, value) in self.bindings(seat, &device, &mapping, layout, plan) {
                let key = format!("player_{}_{key}", seat.slot);
                seat::put(config, "Controls", &key, scalar(&value))?;
            }
        }
        if wants {
            seat::put(config, "Controls", "mouse_panning", Value::Boolean(mouse))?;
        }
        if let Some(combo) = quit {
            let warning = self.quit_shortcut(config, &seats, combo)?;
            files.warnings.extend(warning);
        }
        Ok(())
    }

    /// Writes the controller shortcut that exits Eden: the combo as the Switch buttons the first
    /// player's layout makes of its elements.
    fn quit_shortcut(
        &self,
        config: &mut OpenFile,
        seats: &[Seat<'_>],
        combo: &[crate::layout::Element],
    ) -> Result<Option<String>, AdapterError> {
        let Some(layout) = seats.first().and_then(|seat| seat.layout(SYSTEM)) else {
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
        seat::put(config, "UI", EXIT, Value::String(names.join("+")))?;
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
        let seats = seat::seats(plan);
        let mut selected = Vec::new();
        for seat in &seats {
            let Some(layout) = seat.game_layout(SYSTEM, id) else {
                continue;
            };
            let Some((device, mapping)) = self.device_of(install, plan, seat)? else {
                continue;
            };
            // One input profile file holds one player's pad.
            let path = if seat.slot == 0 {
                profile_path.clone()
            } else {
                profile_path.with_file_name(format!("{name}-{}.ini", seat.slot + 1))
            };
            let profile = seat::beside(files, &self.name, "input profile", &path, Format::QtIni)?;
            for (key, value) in self.bindings(seat, &device, &mapping, layout, plan) {
                if key == "connected" || key == "vibration_enabled" {
                    continue;
                }
                seat::put(profile, "Controls", &key, scalar(&value))?;
            }
            let stem = path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            selected.push((seat.slot, stem));
        }
        if selected.is_empty() {
            return Ok(());
        }
        let game = self.game_file(install, id, GAME_FILE)?;
        let settings =
            seat::settings_with(files, &game, || self.open_game(install, id, GAME_FILE))?;
        for (slot, stem) in selected {
            seat::put(
                settings,
                "Controls",
                &format!("player_{slot}_profile_name"),
                Value::String(stem),
            )?;
        }
        Ok(())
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
