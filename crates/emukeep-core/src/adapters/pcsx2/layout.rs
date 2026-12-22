//! PCSX2's controller layout: the bindings of `[PadN]`, the `[Hotkeys]`, and the input profile a
//! game with a layout of its own selects.

use super::{CONFIG, GAME_FILE, Pcsx2Adapter};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::Format;
use crate::adapters::seat::{self, Axis, Seat, Source, Stick};
use crate::intent::Value;
use crate::layout::{Element, Hotkey, HotkeySet, LayoutPlan, ResolvedLayout};

/// The system PCSX2 renders a layout of.
pub(super) const SYSTEM: &str = "ps2";

/// The input profile a game's layout is written as.
fn profile_name(id: &str) -> String {
    format!("emukeep-{SYSTEM}-{id}")
}

/// How `[Hotkeys]` names each action of the set.
const HOTKEYS: [(Hotkey, &str); 7] = [
    (Hotkey::Quit, "ShutdownVM"),
    (Hotkey::Menu, "OpenPauseMenu"),
    (Hotkey::SaveState, "SaveStateToSlot"),
    (Hotkey::LoadState, "LoadStateFromSlot"),
    (Hotkey::NextSlot, "NextSaveStateSlot"),
    (Hotkey::PreviousSlot, "PreviousSaveStateSlot"),
    (Hotkey::FastForward, "ToggleTurbo"),
];

/// The button controls and the keys they are.
const BUTTONS: [(&str, &str); 17] = [
    ("analog", "Analog"),
    ("dpad_up", "Up"),
    ("dpad_right", "Right"),
    ("dpad_down", "Down"),
    ("dpad_left", "Left"),
    ("triangle", "Triangle"),
    ("circle", "Circle"),
    ("cross", "Cross"),
    ("square", "Square"),
    ("select", "Select"),
    ("start", "Start"),
    ("l1", "L1"),
    ("l2", "L2"),
    ("r1", "R1"),
    ("r2", "R2"),
    ("l3", "L3"),
    ("r3", "R3"),
];

/// The keys of a stick, up, right, down and left.
const STICKS: [(&str, [&str; 4]); 2] = [
    ("left_stick", ["LUp", "LRight", "LDown", "LLeft"]),
    ("right_stick", ["RUp", "RRight", "RDown", "RLeft"]),
];

impl Pcsx2Adapter {
    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        let seats = seat::seats(plan);
        let has_layout = seats.iter().any(|seat| seat.layout(SYSTEM).is_some());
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
        let config = seat::own(files, &self.name, CONFIG, path, Format::Ini)?;
        sources(config)?;
        for seat in &seats {
            if let Some(layout) = seat.layout(SYSTEM) {
                pad(config, seat, layout)?;
            }
        }
        if let (Some(set), Some(first)) = (hotkeys, seats.first()) {
            let keep = seats
                .iter()
                .find_map(|seat| seat.layout(SYSTEM))
                .is_some_and(|layout| layout.keep_keyboard);
            self.hotkeys(config, first, set, keep)?;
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
        let seats = seat::seats(plan);
        if !seats
            .iter()
            .any(|seat| seat.game_layout(SYSTEM, id).is_some())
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
        let profile = seat::beside(
            files,
            &self.name,
            "input profile",
            &profile_path,
            Format::Ini,
        )?;
        for seat in &seats {
            if let Some(layout) = seat.game_layout(SYSTEM, id) {
                pad(profile, seat, layout)?;
            }
        }
        if let (Some(set), Some(first)) = (plan.hotkeys.as_ref(), seats.first()) {
            let keep = first
                .game_layout(SYSTEM, id)
                .is_some_and(|layout| layout.keep_keyboard);
            self.hotkeys(profile, first, set, keep)?;
        }
        let game = self.game_file(install, id, GAME_FILE)?;
        let settings = seat::beside(files, &self.name, GAME_FILE, &game, Format::Ini)?;
        seat::put(settings, "EmuCore", "InputProfileName", Value::String(name))?;
        Ok(())
    }

    fn hotkeys(
        &self,
        file: &mut OpenFile,
        seat: &Seat<'_>,
        set: &HotkeySet,
        keep_keyboard: bool,
    ) -> Result<(), AdapterError> {
        let index = seat.sdl_index();
        for (hotkey, key) in HOTKEYS {
            let Some(combo) = set.combo(hotkey) else {
                continue;
            };
            let joined = combo
                .iter()
                .map(|element| binding(index, *element))
                .collect::<Vec<_>>()
                .join(" & ");
            seat::bind(file, "Hotkeys", key, &[joined], &|line| {
                keep_keyboard && is_keyboard(line)
            })?;
        }
        Ok(())
    }
}

/// Turns the SDL input source on, which every binding needs.
fn sources(file: &mut OpenFile) -> Result<(), AdapterError> {
    for key in ["SDL", "SDLControllerEnhancedMode"] {
        seat::put(file, "InputSources", key, Value::Boolean(true))?;
    }
    Ok(())
}

/// The bindings of one player's `[PadN]`.
fn pad(file: &mut OpenFile, seat: &Seat<'_>, layout: &ResolvedLayout) -> Result<(), AdapterError> {
    let section = format!("Pad{}", seat.slot + 1);
    let index = seat.sdl_index();
    seat::put(
        file,
        &section,
        "Type",
        Value::String("DualShock2".to_owned()),
    )?;
    let keep = |line: &str| layout.keep_keyboard && is_keyboard(line);
    for (control, key) in BUTTONS {
        let ours: Vec<String> = layout
            .controls
            .get(control)
            .map(|element| binding(index, *element))
            .into_iter()
            .collect();
        seat::bind(file, &section, key, &ours, &keep)?;
    }
    for (control, keys) in STICKS {
        let element = layout.controls.get(control).copied();
        for (key, direction) in keys.into_iter().zip(Direction::ALL) {
            let ours: Vec<String> = element
                .map(|element| stick_binding(index, element, direction))
                .into_iter()
                .collect();
            seat::bind(file, &section, key, &ours, &keep)?;
        }
    }
    for motor in ["LargeMotor", "SmallMotor"] {
        let ours = [format!("SDL-{index}/{motor}")];
        seat::bind(file, &section, motor, &ours, &keep)?;
    }
    Ok(())
}

/// Whether a binding is of the keyboard or the mouse.
fn is_keyboard(line: &str) -> bool {
    line.starts_with("Keyboard/") || line.starts_with("Pointer-")
}

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Right,
    Down,
    Left,
}

impl Direction {
    const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];
}

/// PCSX2's name of an axis.
fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::LeftX => "LeftX",
        Axis::LeftY => "LeftY",
        Axis::RightX => "RightX",
        Axis::RightY => "RightY",
        Axis::LeftTrigger => "LeftTrigger",
        Axis::RightTrigger => "RightTrigger",
    }
}

/// PCSX2's name of a button of SDL's.
fn button_name(button: u8) -> &'static str {
    match button {
        0 => "FaceSouth",
        1 => "FaceEast",
        2 => "FaceWest",
        3 => "FaceNorth",
        4 => "Back",
        5 => "Guide",
        6 => "Start",
        7 => "LeftStick",
        8 => "RightStick",
        9 => "LeftShoulder",
        10 => "RightShoulder",
        11 => "DPadUp",
        12 => "DPadDown",
        13 => "DPadLeft",
        14 => "DPadRight",
        15 => "Misc1",
        16 => "Paddle1",
        17 => "Paddle2",
        18 => "Paddle3",
        19 => "Paddle4",
        _ => "Touchpad",
    }
}

/// What a button control bound to `element` is on pad `index`.
fn binding(index: usize, element: Element) -> String {
    match Source::of(element) {
        Source::Button(button) => format!("SDL-{index}/{}", button_name(button)),
        Source::Half { axis, positive } => {
            let sign = if positive { '+' } else { '-' };
            format!("SDL-{index}/{sign}{}", axis_name(axis))
        }
        // A whole stick has no one binding; its click is the nearest a button gets.
        Source::Whole(Stick::Left) => format!("SDL-{index}/LeftStick"),
        Source::Whole(Stick::Right) => format!("SDL-{index}/RightStick"),
    }
}

/// What the `direction` of a stick control bound to `element` is on pad `index`.
fn stick_binding(index: usize, element: Element, direction: Direction) -> String {
    match Source::of(element) {
        Source::Whole(stick) => {
            let (x, y) = Source::stick_axes(stick);
            let (axis, sign) = match direction {
                Direction::Up => (y, '-'),
                Direction::Down => (y, '+'),
                Direction::Left => (x, '-'),
                Direction::Right => (x, '+'),
            };
            format!("SDL-{index}/{sign}{}", axis_name(axis))
        }
        _ => binding(index, element),
    }
}
