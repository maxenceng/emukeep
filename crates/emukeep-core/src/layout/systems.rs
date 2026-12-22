//! The emulated systems a layout is written for, and the controls each has.
//!
//! A control is a button or a stick of the emulated pad. The names are the intent's, lowercase
//! with underscores, and they say what the control is on the emulated pad, so one layout serves
//! every emulator of its system.

use super::{Element, Motion};

/// What a control takes: a button takes any element but a whole stick, a stick takes a whole one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Button,
    Stick,
}

/// The letter a Nintendo face button is printed with. A layout in `labels` mode puts the control
/// on the pad's button of that letter instead of on its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    A,
    B,
    X,
    Y,
}

/// One control of an emulated pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub name: &'static str,
    pub kind: Kind,
    /// The Nintendo face button the control is, when it is one.
    pub face: Option<Face>,
}

const fn button(name: &'static str) -> Control {
    Control {
        name,
        kind: Kind::Button,
        face: None,
    }
}

const fn stick(name: &'static str) -> Control {
    Control {
        name,
        kind: Kind::Stick,
        face: None,
    }
}

const fn face(name: &'static str, face: Face) -> Control {
    Control {
        name,
        kind: Kind::Button,
        face: Some(face),
    }
}

/// An emulated system and the controls of its pad.
#[derive(Debug, Clone, Copy)]
pub struct System {
    pub name: &'static str,
    pub controls: &'static [Control],
}

impl System {
    pub fn control(&self, name: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.name == name)
    }

    /// The controls' names, for a message that lists them.
    pub fn control_names(&self) -> String {
        self.controls
            .iter()
            .map(|control| control.name)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Every system a layout can be written for.
pub const SYSTEMS: &[System] = &[
    System {
        name: "gamecube",
        controls: &[
            button("a"),
            button("b"),
            button("x"),
            button("y"),
            button("z"),
            button("start"),
            button("l"),
            button("r"),
            button("dpad_up"),
            button("dpad_down"),
            button("dpad_left"),
            button("dpad_right"),
            stick("main_stick"),
            stick("c_stick"),
            button("main_stick_modifier"),
        ],
    },
    System {
        name: "wii",
        controls: &[
            button("a"),
            button("b"),
            button("one"),
            button("two"),
            button("minus"),
            button("plus"),
            button("home"),
            button("dpad_up"),
            button("dpad_down"),
            button("dpad_left"),
            button("dpad_right"),
            button("shake"),
            stick("pointer"),
            button("pointer_recenter"),
            button("nunchuk_c"),
            button("nunchuk_z"),
            stick("nunchuk_stick"),
            button("nunchuk_shake"),
            face("classic_a", Face::A),
            face("classic_b", Face::B),
            face("classic_x", Face::X),
            face("classic_y", Face::Y),
            button("classic_zl"),
            button("classic_zr"),
            button("classic_l"),
            button("classic_r"),
            button("classic_minus"),
            button("classic_plus"),
            button("classic_home"),
            button("classic_dpad_up"),
            button("classic_dpad_down"),
            button("classic_dpad_left"),
            button("classic_dpad_right"),
            stick("classic_left_stick"),
            stick("classic_right_stick"),
        ],
    },
    System {
        name: "wiiu",
        controls: &[
            face("a", Face::A),
            face("b", Face::B),
            face("x", Face::X),
            face("y", Face::Y),
            button("l"),
            button("r"),
            button("zl"),
            button("zr"),
            button("plus"),
            button("minus"),
            button("dpad_up"),
            button("dpad_down"),
            button("dpad_left"),
            button("dpad_right"),
            button("left_stick_click"),
            button("right_stick_click"),
            stick("left_stick"),
            stick("right_stick"),
        ],
    },
    System {
        name: "switch",
        controls: &[
            face("a", Face::A),
            face("b", Face::B),
            face("x", Face::X),
            face("y", Face::Y),
            button("l"),
            button("r"),
            button("zl"),
            button("zr"),
            button("plus"),
            button("minus"),
            button("home"),
            button("dpad_up"),
            button("dpad_down"),
            button("dpad_left"),
            button("dpad_right"),
            button("left_stick_click"),
            button("right_stick_click"),
            stick("left_stick"),
            stick("right_stick"),
        ],
    },
    System {
        name: "3ds",
        controls: &[
            face("a", Face::A),
            face("b", Face::B),
            face("x", Face::X),
            face("y", Face::Y),
            button("l"),
            button("r"),
            button("zl"),
            button("zr"),
            button("start"),
            button("select"),
            button("home"),
            button("dpad_up"),
            button("dpad_down"),
            button("dpad_left"),
            button("dpad_right"),
            stick("circle_pad"),
            stick("c_stick"),
        ],
    },
    System {
        name: "ps1",
        controls: PLAYSTATION,
    },
    System {
        name: "ps2",
        controls: PLAYSTATION,
    },
    System {
        name: "retropad",
        controls: &[
            face("a", Face::A),
            face("b", Face::B),
            face("x", Face::X),
            face("y", Face::Y),
            button("l"),
            button("r"),
            button("l2"),
            button("r2"),
            button("l3"),
            button("r3"),
            button("select"),
            button("start"),
            button("dpad_up"),
            button("dpad_down"),
            button("dpad_left"),
            button("dpad_right"),
            stick("left_stick"),
            stick("right_stick"),
        ],
    },
];

/// The controls of a DualShock, which PS1 and PS2 share.
const PLAYSTATION: &[Control] = &[
    button("cross"),
    button("circle"),
    button("square"),
    button("triangle"),
    button("l1"),
    button("r1"),
    button("l2"),
    button("r2"),
    button("l3"),
    button("r3"),
    button("select"),
    button("start"),
    button("analog"),
    button("dpad_up"),
    button("dpad_down"),
    button("dpad_left"),
    button("dpad_right"),
    stick("left_stick"),
    stick("right_stick"),
];

/// The system the intent calls `name`.
/// Whether a layout of `system` may name a motion source: the systems whose pads have motion.
pub fn has_motion(system: &str) -> bool {
    matches!(system, "wii" | "wiiu" | "switch" | "3ds")
}

/// The motion source a system's layout writes when it names none: the pad for the Wii U and the
/// Switch, whose games aim and steer with the gyro. `None` elsewhere: no motion is turned on, and
/// the Wii's and the 3DS's emulators keep the motion they have.
pub fn default_motion(system: &str) -> Option<Motion> {
    matches!(system, "wiiu" | "switch").then_some(Motion::Pad)
}

/// The systems a layout may name a motion source for, for a message that lists them.
pub fn motion_systems() -> String {
    SYSTEMS
        .iter()
        .filter(|system| has_motion(system.name))
        .map(|system| system.name)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn system(name: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|system| system.name == name)
}

/// The name of every system, for a message that lists them.
pub fn system_names() -> String {
    SYSTEMS
        .iter()
        .map(|system| system.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Why `element` cannot be the element of `control`, when it cannot: a stick control takes a whole
/// stick, and any other takes none.
pub fn element_problem(control: &Control, element: Element) -> Option<String> {
    match (control.kind, element.is_stick()) {
        (Kind::Stick, false) => Some(format!(
            "`{}` is a stick: expected left_stick or right_stick",
            control.name
        )),
        (Kind::Button, true) => Some(format!(
            "`{}` is a button: a whole stick is not a button, expected one of the other elements",
            control.name
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_has_unique_control_names() {
        for system in SYSTEMS {
            let mut names: Vec<_> = system.controls.iter().map(|c| c.name).collect();
            names.sort_unstable();
            let before = names.len();
            names.dedup();
            assert_eq!(names.len(), before, "{} repeats a control", system.name);
        }
    }

    #[test]
    fn a_stick_takes_a_whole_stick_and_a_button_takes_none() {
        let gamecube = system("gamecube").expect("gamecube");
        let stick = gamecube.control("main_stick").expect("a stick");
        let button = gamecube.control("a").expect("a button");

        assert_eq!(element_problem(stick, Element::LeftStick), None);
        assert!(element_problem(stick, Element::South).is_some());
        assert_eq!(element_problem(button, Element::South), None);
        assert!(element_problem(button, Element::RightStick).is_some());
    }
}
