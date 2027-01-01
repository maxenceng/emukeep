use super::{self as player_slot, Axis, PlayerSlot, Source, Stick};
use crate::adapters::AdapterError;
use crate::adapters::adapter::{OpenFile, Pins};
use crate::intent::Value;
use crate::layout::{Element, Hotkey, HotkeySet, ResolvedLayout};

pub(in crate::adapters) struct PadKind {
    pub pad_type: &'static str,
    pub buttons: &'static [(&'static str, &'static str)],
    pub hotkeys: &'static [(Hotkey, &'static str)],
}

pub(in crate::adapters) const PLAYSTATION_BUTTONS: &[(&str, &str)] = &[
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

const STICKS: [(&str, [&str; 4]); 2] = [
    ("left_stick", ["LUp", "LRight", "LDown", "LLeft"]),
    ("right_stick", ["RUp", "RRight", "RDown", "RLeft"]),
];

pub(in crate::adapters) fn hotkeys(
    file: &mut OpenFile,
    player: &PlayerSlot<'_>,
    set: &HotkeySet,
    keep_keyboard: bool,
    kind: &PadKind,
) -> Result<(), AdapterError> {
    let index = player.sdl_index();
    for (hotkey, key) in kind.hotkeys {
        let Some(combo) = set.combo(*hotkey) else {
            continue;
        };
        let joined = combo
            .iter()
            .map(|element| binding(index, *element))
            .collect::<Vec<_>>()
            .join(" & ");
        player_slot::bind(file, "Hotkeys", key, &[joined], &|line| {
            keep_keyboard && is_keyboard(line)
        })?;
    }
    Ok(())
}

pub(in crate::adapters) fn is_pinned(pins: &Pins, config: &str, slot: usize) -> bool {
    pins.has(config, &format!("Pad{}", slot + 1), "Type")
}

pub(in crate::adapters) fn pinned_types(
    profile: &mut OpenFile,
    pins: &Pins,
    config: &str,
) -> Result<(), AdapterError> {
    for n in 1..=8 {
        let section = format!("Pad{n}");
        if let Some(value) = pins.get(config, &section, "Type") {
            player_slot::put_or_remove(profile, &section, "Type", value.cloned())?;
        }
    }
    Ok(())
}

pub(in crate::adapters) fn pad(
    file: &mut OpenFile,
    player: &PlayerSlot<'_>,
    layout: &ResolvedLayout,
    kind: &PadKind,
    typed: bool,
) -> Result<(), AdapterError> {
    let section = format!("Pad{}", player.slot + 1);
    let index = player.sdl_index();
    if typed {
        let kind = Value::String(kind.pad_type.to_owned());
        player_slot::put(file, &section, "Type", kind)?;
    }
    let keep = |line: &str| layout.keep_keyboard && is_keyboard(line);
    for (control, key) in kind.buttons {
        let ours: Vec<String> = layout
            .controls
            .get(*control)
            .map(|element| binding(index, *element))
            .into_iter()
            .collect();
        player_slot::bind(file, &section, key, &ours, &keep)?;
    }
    for (control, keys) in STICKS {
        let element = layout.controls.get(control).copied();
        for (key, direction) in keys.iter().zip(Direction::ALL) {
            let ours: Vec<String> = element
                .map(|element| stick_binding(index, element, direction))
                .into_iter()
                .collect();
            player_slot::bind(file, &section, key, &ours, &keep)?;
        }
    }
    for motor in ["LargeMotor", "SmallMotor"] {
        let ours = [format!("SDL-{index}/{motor}")];
        player_slot::bind(file, &section, motor, &ours, &keep)?;
    }
    Ok(())
}

pub(in crate::adapters) fn is_keyboard(line: &str) -> bool {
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

pub(in crate::adapters) fn binding(index: usize, element: Element) -> String {
    match Source::of(element) {
        Source::Button(button) => format!("SDL-{index}/{}", button_name(button)),
        Source::Half { axis, positive } => {
            let sign = if positive { '+' } else { '-' };
            format!("SDL-{index}/{sign}{}", axis_name(axis))
        }
        Source::Whole(Stick::Left) => format!("SDL-{index}/LeftStick"),
        Source::Whole(Stick::Right) => format!("SDL-{index}/RightStick"),
    }
}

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
