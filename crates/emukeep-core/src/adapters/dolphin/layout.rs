//! Dolphin's controller layout: the `[GCPadN]` and `[WiimoteN]` sections of `GCPadNew.ini` and
//! `WiimoteNew.ini`, `Hotkeys.ini`, and the profile a game with a layout of its own selects.

use std::path::{Path, PathBuf};

use super::DolphinAdapter;
use super::keys::GAME_FILE;
use super::plugging::{self, Socket};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::player_slot::{self, Axis, PlayerSlot, Source, Stick};
use crate::intent::Value;
use crate::layout::{
    ConnectedFacts, Element, Hotkey, HotkeySet, LayoutPlan, Motion, ResolvedLayout,
};

/// How `Hotkeys.ini` names each action of the set.
pub(super) const HOTKEYS: &[(Hotkey, &str)] = &[
    (Hotkey::Quit, "General/Exit"),
    (Hotkey::Menu, "General/Toggle Pause"),
    (Hotkey::SaveState, "Save State/Save to Selected Slot"),
    (Hotkey::LoadState, "Load State/Load from Selected Slot"),
    (
        Hotkey::NextSlot,
        "Other State Hotkeys/Increase Selected State Slot",
    ),
    (
        Hotkey::PreviousSlot,
        "Other State Hotkeys/Decrease Selected State Slot",
    ),
    (
        Hotkey::FastForward,
        "Emulation Speed/Disable Emulation Speed Limit",
    ),
];

/// What a control of the layout is in the pad's section.
enum Place {
    /// One or more keys that hold the same input.
    Keys(&'static [&'static str]),
    /// A stick: the keys `<prefix>/Up`, `/Down`, `/Left` and `/Right`.
    Stick(&'static str),
}

use Place::{Keys, Stick as Sticks};

const GAMECUBE: &[(&str, Place)] = &[
    ("a", Keys(&["Buttons/A"])),
    ("b", Keys(&["Buttons/B"])),
    ("x", Keys(&["Buttons/X"])),
    ("y", Keys(&["Buttons/Y"])),
    ("z", Keys(&["Buttons/Z"])),
    ("start", Keys(&["Buttons/Start"])),
    ("l", Keys(&["Triggers/L", "Triggers/L-Analog"])),
    ("r", Keys(&["Triggers/R", "Triggers/R-Analog"])),
    ("dpad_up", Keys(&["D-Pad/Up"])),
    ("dpad_down", Keys(&["D-Pad/Down"])),
    ("dpad_left", Keys(&["D-Pad/Left"])),
    ("dpad_right", Keys(&["D-Pad/Right"])),
    ("main_stick", Sticks("Main Stick")),
    ("c_stick", Sticks("C-Stick")),
    ("main_stick_modifier", Keys(&["Main Stick/Modifier"])),
];

const WII: &[(&str, Place)] = &[
    ("a", Keys(&["Buttons/A"])),
    ("b", Keys(&["Buttons/B"])),
    ("one", Keys(&["Buttons/1"])),
    ("two", Keys(&["Buttons/2"])),
    ("minus", Keys(&["Buttons/-"])),
    ("plus", Keys(&["Buttons/+"])),
    ("home", Keys(&["Buttons/Home"])),
    ("dpad_up", Keys(&["D-Pad/Up"])),
    ("dpad_down", Keys(&["D-Pad/Down"])),
    ("dpad_left", Keys(&["D-Pad/Left"])),
    ("dpad_right", Keys(&["D-Pad/Right"])),
    ("shake", Keys(&["Shake/X", "Shake/Y", "Shake/Z"])),
    ("pointer", Sticks("IR")),
    ("pointer_recenter", Keys(&["IR/Recenter"])),
    ("nunchuk_c", Keys(&["Nunchuk/Buttons/C"])),
    ("nunchuk_z", Keys(&["Nunchuk/Buttons/Z"])),
    ("nunchuk_stick", Sticks("Nunchuk/Stick")),
    (
        "nunchuk_shake",
        Keys(&["Nunchuk/Shake/X", "Nunchuk/Shake/Y", "Nunchuk/Shake/Z"]),
    ),
    ("classic_a", Keys(&["Classic/Buttons/A"])),
    ("classic_b", Keys(&["Classic/Buttons/B"])),
    ("classic_x", Keys(&["Classic/Buttons/X"])),
    ("classic_y", Keys(&["Classic/Buttons/Y"])),
    ("classic_zl", Keys(&["Classic/Buttons/ZL"])),
    ("classic_zr", Keys(&["Classic/Buttons/ZR"])),
    (
        "classic_l",
        Keys(&["Classic/Triggers/L", "Classic/Triggers/L-Analog"]),
    ),
    (
        "classic_r",
        Keys(&["Classic/Triggers/R", "Classic/Triggers/R-Analog"]),
    ),
    ("classic_minus", Keys(&["Classic/Buttons/-"])),
    ("classic_plus", Keys(&["Classic/Buttons/+"])),
    ("classic_home", Keys(&["Classic/Buttons/Home"])),
    ("classic_dpad_up", Keys(&["Classic/D-Pad/Up"])),
    ("classic_dpad_down", Keys(&["Classic/D-Pad/Down"])),
    ("classic_dpad_left", Keys(&["Classic/D-Pad/Left"])),
    ("classic_dpad_right", Keys(&["Classic/D-Pad/Right"])),
    ("classic_left_stick", Sticks("Classic/Left Stick")),
    ("classic_right_stick", Sticks("Classic/Right Stick")),
];

/// One system Dolphin renders.
struct System {
    name: &'static str,
    /// The logical file of the pad sections.
    file: &'static str,
    /// `GCPad` or `Wiimote`: the section's name before the number, and the profile folder.
    section: &'static str,
    /// The `[Controls]` key of a game that selects a profile, before the number.
    selector: &'static str,
    places: &'static [(&'static str, Place)],
    /// Settings the layout needs beside the bindings.
    settings: &'static [(&'static str, &'static str)],
    /// Where the player in a slot is plugged in.
    socket: fn(usize) -> Socket,
}

const SYSTEMS: [System; 2] = [
    System {
        name: "gamecube",
        file: "GCPadNew.ini",
        section: "GCPad",
        selector: "PadProfile",
        places: GAMECUBE,
        settings: &[("Rumble/Motor", "Strong")],
        socket: Socket::port,
    },
    System {
        name: "wii",
        file: "WiimoteNew.ini",
        section: "Wiimote",
        selector: "WiimoteProfile",
        places: WII,
        settings: &[("Rumble/Motor", "Strong"), ("IR/Relative Input", "True")],
        socket: Socket::remote,
    },
];

/// The Wii Remote's motion keys and the input of the SDL pad each reads when the motion source is
/// the pad: its accelerometer and gyro, by the names Dolphin's SDL backend gives their axes.
pub(super) const MOTION: [(&str, &str); 12] = [
    ("IMUAccelerometer/Up", "Accel Up"),
    ("IMUAccelerometer/Down", "Accel Down"),
    ("IMUAccelerometer/Left", "Accel Left"),
    ("IMUAccelerometer/Right", "Accel Right"),
    ("IMUAccelerometer/Forward", "Accel Forward"),
    ("IMUAccelerometer/Backward", "Accel Backward"),
    ("IMUGyroscope/Pitch Up", "Gyro Pitch Up"),
    ("IMUGyroscope/Pitch Down", "Gyro Pitch Down"),
    ("IMUGyroscope/Roll Left", "Gyro Roll Left"),
    ("IMUGyroscope/Roll Right", "Gyro Roll Right"),
    ("IMUGyroscope/Yaw Left", "Gyro Yaw Left"),
    ("IMUGyroscope/Yaw Right", "Gyro Yaw Right"),
];

/// Writes the Wii Remote motion of `section` for `motion`: the pad's sensors, or none, which
/// removes the keys as Dolphin's own default has them. `None` leaves them as they are; a DSU server
/// is refused when the intent loads.
fn motion(file: &mut OpenFile, section: &str, motion: Option<Motion>) -> Result<(), AdapterError> {
    for (key, input) in MOTION {
        let at = player_slot::key_of(file, Some(section), key);
        match motion {
            Some(Motion::Pad) => file.codec.set(&at, &Value::String(quoted(input)))?,
            Some(Motion::Off) => file.codec.unset(&at)?,
            Some(Motion::Dsu) | None => {}
        }
    }
    Ok(())
}

/// The systems Dolphin renders a layout of.
pub(super) const SYSTEM_NAMES: &[&str] = &["gamecube", "wii"];

fn profile_name(system: &str, id: &str) -> String {
    format!("emukeep-{system}-{id}")
}

/// Dolphin's name of an input of an SDL pad.
fn input(element: Element) -> String {
    let name = match Source::of(element) {
        Source::Button(button) => match button {
            0 => "Button S",
            1 => "Button E",
            2 => "Button W",
            3 => "Button N",
            4 => "Back",
            5 => "Guide",
            6 => "Start",
            7 => "Thumb L",
            8 => "Thumb R",
            9 => "Shoulder L",
            10 => "Shoulder R",
            11 => "Pad N",
            12 => "Pad S",
            13 => "Pad W",
            14 => "Pad E",
            15 => "Misc 1",
            16 => "Paddle 1",
            17 => "Paddle 2",
            18 => "Paddle 3",
            19 => "Paddle 4",
            _ => "Touchpad",
        }
        .to_owned(),
        Source::Half { axis, positive } => {
            let sign = if positive { '+' } else { '-' };
            match axis {
                Axis::LeftX => format!("Left X{sign}"),
                Axis::LeftY => format!("Left Y{sign}"),
                Axis::RightX => format!("Right X{sign}"),
                Axis::RightY => format!("Right Y{sign}"),
                Axis::LeftTrigger => "Trigger L".to_owned(),
                Axis::RightTrigger => "Trigger R".to_owned(),
            }
        }
        Source::Whole(Stick::Left) => "Thumb L".to_owned(),
        Source::Whole(Stick::Right) => "Thumb R".to_owned(),
    };
    quoted(&name)
}

/// A name with a space is quoted with backticks, as Dolphin writes it.
fn quoted(name: &str) -> String {
    if name.contains(' ') || name.contains('+') || name.contains('-') {
        format!("`{name}`")
    } else {
        name.to_owned()
    }
}

/// The input a direction of the whole stick `element` is.
fn stick_input(element: Element, direction: &str) -> String {
    let Source::Whole(stick) = Source::of(element) else {
        return input(element);
    };
    let (x, y) = Source::stick_axes(stick);
    let (axis, sign) = match direction {
        "Up" => (y, '-'),
        "Down" => (y, '+'),
        "Left" => (x, '-'),
        _ => (x, '+'),
    };
    let side = match axis {
        Axis::LeftX | Axis::LeftY => "Left",
        _ => "Right",
    };
    let letter = if matches!(axis, Axis::LeftX | Axis::RightX) {
        'X'
    } else {
        'Y'
    };
    format!("`{side} {letter}{sign}`")
}

/// The device of the pad of `player`: Dolphin counts the pads of one name, in the order SDL lists
/// them.
fn device(player: &PlayerSlot<'_>, connected: &[ConnectedFacts]) -> Option<String> {
    let pad = player.pad?;
    let earlier = connected
        .iter()
        .filter(|other| other.name == pad.name && other.order < pad.order)
        .count();
    Some(format!("SDL/{earlier}/{}", pad.name))
}

/// Whether a value Dolphin holds names an input of a device other than the section's own.
fn has_other_device(value: &str) -> bool {
    ["`XInput2/", "`evdev/", "`DInput/", "`Pointer"]
        .iter()
        .any(|device| value.contains(device))
}

/// Sets `key` of `section` to `ours`, keeping what binds another device when `keep`.
fn bind(
    file: &mut OpenFile,
    section: &str,
    key: &str,
    ours: &str,
    keep: bool,
) -> Result<(), AdapterError> {
    let at = player_slot::key_of(file, Some(section), key);
    let held = file.codec.get(&at)?.map(|value| match value {
        Value::String(text) => text,
        other => format!("{other:?}"),
    });
    let wanted = match held {
        Some(held) if keep && has_other_device(&held) && !held.starts_with(ours) => {
            format!("{ours} | {held}")
        }
        Some(held) if keep && has_other_device(&held) => held,
        _ => ours.to_owned(),
    };
    file.codec.set(&at, &Value::String(wanted))?;
    Ok(())
}

/// One player's section: the device, the settings and what each control is.
fn section(
    file: &mut OpenFile,
    system: &System,
    name: &str,
    device: &str,
    layout: &ResolvedLayout,
) -> Result<(), AdapterError> {
    let at = player_slot::key_of(file, Some(name), "Device");
    file.codec.set(&at, &Value::String(device.to_owned()))?;
    for (key, value) in system.settings {
        file.codec.set(
            &player_slot::key_of(file, Some(name), key),
            &Value::String((*value).to_owned()),
        )?;
    }
    if system.name == "wii" {
        motion(file, name, layout.motion)?;
    }
    for (control, place) in system.places {
        let Some(element) = layout.controls.get(*control).copied() else {
            continue;
        };
        match place {
            Keys(keys) => {
                for key in *keys {
                    bind(file, name, key, &input(element), layout.keep_keyboard)?;
                }
            }
            Sticks(prefix) => {
                for direction in ["Up", "Down", "Left", "Right"] {
                    let key = format!("{prefix}/{direction}");
                    bind(
                        file,
                        name,
                        &key,
                        &stick_input(element, direction),
                        layout.keep_keyboard,
                    )?;
                }
            }
        }
    }
    Ok(())
}

impl DolphinAdapter {
    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let players = player_slot::players(plan);
        for system in &SYSTEMS {
            for player in &players {
                let (Some(layout), Some(device)) =
                    (player.layout(system.name), device(player, &plan.connected))
                else {
                    continue;
                };
                let path = self.logical(install, system.file)?;
                let file = player_slot::own(files, &self.name, system.file, &path, Format::Ini)?;
                let name = format!("{}{}", system.section, player.slot + 1);
                section(file, system, &name, &device, layout)?;
                let socket = (system.socket)(player.slot);
                if socket.is_pinned(&files.pins) {
                    continue;
                }
                // The bindings are of use without it: the player can be plugged in in Dolphin.
                if let Err(err) = self
                    .ini(install, files, socket.file)
                    .and_then(|file| socket.plug(file))
                {
                    files.warnings.push(format!(
                        "player {} of {} is not plugged in: {err}",
                        player.slot + 1,
                        self.name
                    ));
                }
            }
            let absent = player_slot::absent(plan, system.name);
            let (unplugged, not) =
                player_slot::unplug_each(absent, &self.name, system.name, |slot| {
                    let socket = (system.socket)(slot);
                    if socket.is_pinned(&files.pins) {
                        return Ok(false);
                    }
                    let file = self.ini(install, files, system.file)?;
                    if !plugging::set_to_a_pad(file, &format!("{}{}", system.section, slot + 1)) {
                        return Ok(false);
                    }
                    socket.unplug(self.ini(install, files, socket.file)?)
                });
            files.unplugged.extend(unplugged);
            files.warnings.extend(not);
        }
        if let (Some(set), Some(first)) = (plan.hotkeys.as_ref(), players.first())
            && let Some(device) = device(first, &plan.connected)
        {
            let path = self.logical(install, "Hotkeys.ini")?;
            let file = player_slot::own(files, &self.name, "Hotkeys.ini", &path, Format::Ini)?;
            hotkeys(file, &device, set)?;
        }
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
        let game = self.game_file(install, id, GAME_FILE)?;
        for system in &SYSTEMS {
            let mut selected: Vec<(usize, String)> = Vec::new();
            for player in &players {
                let (Some(layout), Some(device)) = (
                    player.game_layout(system.name, id),
                    device(player, &plan.connected),
                ) else {
                    continue;
                };
                let name = profile_name(system.name, id);
                let path = self
                    .logical(install, system.file)?
                    .parent()
                    .map_or_else(PathBuf::new, Path::to_path_buf)
                    .join("Profiles")
                    .join(system.section)
                    .join(format!("{name}.ini"));
                // One profile file holds one player's pad, so each player has a file of their own.
                let own = if player.slot == 0 {
                    path.clone()
                } else {
                    path.with_file_name(format!("{name}-{}.ini", player.slot + 1))
                };
                let profile = player_slot::beside(files, &self.name, "profile", &own, Format::Ini)?;
                section(profile, system, "Profile", &device, layout)?;
                let stem = own
                    .file_stem()
                    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
                selected.push((player.slot, stem));
            }
            if selected.is_empty() {
                continue;
            }
            let settings = player_slot::beside(files, &self.name, GAME_FILE, &game, Format::Ini)?;
            for (slot, stem) in selected {
                player_slot::put(
                    settings,
                    "Controls",
                    &format!("{}{}", system.selector, slot + 1),
                    Value::String(stem),
                )?;
            }
        }
        Ok(())
    }

    /// The logical INI file `file` among `files`.
    fn ini<'a>(
        &self,
        install: &Install,
        files: &'a mut GlobalFiles,
        file: &str,
    ) -> Result<&'a mut OpenFile, AdapterError> {
        let path = self.logical(install, file)?;
        player_slot::own(files, &self.name, file, &path, Format::Ini)
    }

    /// Where the logical file `file` is in `install`.
    fn logical(&self, install: &Install, file: &str) -> Result<PathBuf, AdapterError> {
        install
            .files
            .get(file)
            .cloned()
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: file.to_owned(),
            })
    }
}

/// `Hotkeys.ini`: each action is the combo on the first player's pad.
fn hotkeys(file: &mut OpenFile, device: &str, set: &HotkeySet) -> Result<(), AdapterError> {
    let at = player_slot::key_of(file, Some("Hotkeys"), "Device");
    file.codec.set(&at, &Value::String(device.to_owned()))?;
    for (hotkey, key) in HOTKEYS {
        let Some(combo) = set.combo(*hotkey) else {
            continue;
        };
        let inner = combo
            .iter()
            .map(|element| format!("`{}`", input(*element).trim_matches('`')))
            .collect::<Vec<_>>()
            .join("+");
        let value = format!("@({inner})");
        file.codec.set(
            &player_slot::key_of(file, Some("Hotkeys"), key),
            &Value::String(value),
        )?;
    }
    Ok(())
}
