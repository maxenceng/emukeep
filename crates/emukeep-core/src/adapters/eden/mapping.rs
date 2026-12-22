//! A pad's SDL mapping string, read for the raw joystick index of each element: Eden binds the
//! joystick and not the game controller, so the numbers are the pad's own.

use crate::layout::Element;

/// Where an element is on the joystick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Raw {
    Button(u32),
    /// A direction of hat `hat`.
    Hat {
        hat: u32,
        direction: &'static str,
    },
    /// An axis; `positive` for the half pushed away from the centre.
    Axis {
        axis: u32,
        positive: bool,
    },
}

/// The mapping's name of an element that is one button or a hat direction; the axes are named in
/// [`raw`].
fn name(element: Element) -> Option<&'static str> {
    Some(match element {
        Element::South => "a",
        Element::East => "b",
        Element::West => "x",
        Element::North => "y",
        Element::Back => "back",
        Element::Guide => "guide",
        Element::Start => "start",
        Element::L3 => "leftstick",
        Element::R3 => "rightstick",
        Element::L1 => "leftshoulder",
        Element::R1 => "rightshoulder",
        Element::DpadUp => "dpup",
        Element::DpadDown => "dpdown",
        Element::DpadLeft => "dpleft",
        Element::DpadRight => "dpright",
        Element::Misc1 => "misc1",
        Element::Paddle1 => "paddle1",
        Element::Paddle2 => "paddle2",
        Element::Paddle3 => "paddle3",
        Element::Paddle4 => "paddle4",
        Element::Touchpad => "touchpad",
        Element::L2 => "lefttrigger",
        Element::R2 => "righttrigger",
        Element::LeftStickUp | Element::LeftStickDown => "lefty",
        Element::LeftStickLeft | Element::LeftStickRight => "leftx",
        Element::RightStickUp | Element::RightStickDown => "righty",
        Element::RightStickLeft | Element::RightStickRight => "rightx",
        Element::LeftStick | Element::RightStick => return None,
    })
}

/// The token a mapping gives `name`.
fn token<'a>(mapping: &'a str, name: &str) -> Option<&'a str> {
    mapping
        .split(',')
        .filter_map(|entry| entry.split_once(':'))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// The joystick input `element` is on the pad `mapping` describes; `None` when the mapping does not
/// bind it.
pub(super) fn raw(mapping: &str, element: Element) -> Option<Raw> {
    let token = token(mapping, name(element)?)?;
    let token = token.trim_start_matches(['+', '-']).trim_end_matches('~');
    if let Some(number) = token.strip_prefix('b') {
        return number.parse().ok().map(Raw::Button);
    }
    if let Some(hat) = token.strip_prefix('h') {
        let (hat, mask) = hat.split_once('.')?;
        let direction = match mask.parse::<u32>().ok()? {
            1 => "up",
            2 => "right",
            4 => "down",
            8 => "left",
            _ => return None,
        };
        return Some(Raw::Hat {
            hat: hat.parse().ok()?,
            direction,
        });
    }
    let axis = token.strip_prefix('a')?.parse().ok()?;
    let positive = !matches!(
        element,
        Element::LeftStickUp
            | Element::LeftStickLeft
            | Element::RightStickUp
            | Element::RightStickLeft
    );
    Some(Raw::Axis { axis, positive })
}

/// The axes of the whole stick `element` is: x then y.
pub(super) fn stick_axes(mapping: &str, element: Element) -> Option<(u32, u32)> {
    let (x, y) = match element {
        Element::LeftStick => ("leftx", "lefty"),
        Element::RightStick => ("rightx", "righty"),
        _ => return None,
    };
    let axis = |name| {
        token(mapping, name)?
            .trim_start_matches(['+', '-'])
            .trim_end_matches('~')
            .strip_prefix('a')?
            .parse()
            .ok()
    };
    Some((axis(x)?, axis(y)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DS4: &str = "050000004c050000cc09000000006800,PS4 Controller,a:b0,b:b1,back:b4,\
        dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b5,leftshoulder:b9,leftstick:b7,\
        lefttrigger:a4,leftx:a0,lefty:a1,rightshoulder:b10,rightstick:b8,righttrigger:a5,\
        rightx:a2,righty:a3,start:b6,x:b2,y:b3,";

    #[test]
    fn a_button_is_its_joystick_button_number() {
        assert_eq!(raw(DS4, Element::East), Some(Raw::Button(1)));
        assert_eq!(raw(DS4, Element::R1), Some(Raw::Button(10)));
    }

    #[test]
    fn a_dpad_direction_is_a_hat_direction() {
        assert_eq!(
            raw(DS4, Element::DpadLeft),
            Some(Raw::Hat {
                hat: 0,
                direction: "left"
            })
        );
    }

    #[test]
    fn a_trigger_is_an_axis_and_a_stick_has_two() {
        assert_eq!(
            raw(DS4, Element::R2),
            Some(Raw::Axis {
                axis: 5,
                positive: true
            })
        );
        assert_eq!(stick_axes(DS4, Element::RightStick), Some((2, 3)));
    }

    #[test]
    fn what_the_mapping_leaves_out_is_none() {
        assert_eq!(raw(DS4, Element::Touchpad), None);
        assert_eq!(raw(DS4, Element::Paddle1), None);
    }
}
