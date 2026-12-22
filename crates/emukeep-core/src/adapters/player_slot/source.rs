//! What an element of a pad is to SDL: a button, a trigger or half a stick.

use crate::layout::Element;

/// A stick of the pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::adapters) enum Stick {
    Left,
    Right,
}

/// One of SDL's axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::adapters) enum Axis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

impl Axis {
    /// The axis' number in SDL's gamepad mapping.
    pub fn number(self) -> u8 {
        match self {
            Self::LeftX => 0,
            Self::LeftY => 1,
            Self::RightX => 2,
            Self::RightY => 3,
            Self::LeftTrigger => 4,
            Self::RightTrigger => 5,
        }
    }
}

/// An element as SDL reads it from a pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::adapters) enum Source {
    /// A button, by the number SDL2's game controller API gives it: the face buttons 0 to 3, back,
    /// guide, start, the stick clicks, the shoulders and the d-pad 11 to 14, then the extras.
    Button(u8),
    /// A direction of an axis: `positive` when pushed away from the centre, as a trigger is.
    Half { axis: Axis, positive: bool },
    /// A whole stick, for a control that is one.
    Whole(Stick),
}

impl Source {
    /// The source `element` is.
    pub fn of(element: Element) -> Self {
        use Axis::{LeftTrigger, LeftX, LeftY, RightTrigger, RightX, RightY};
        let half = |axis, positive| Self::Half { axis, positive };
        match element {
            Element::South => Self::Button(0),
            Element::East => Self::Button(1),
            Element::West => Self::Button(2),
            Element::North => Self::Button(3),
            Element::Back => Self::Button(4),
            Element::Guide => Self::Button(5),
            Element::Start => Self::Button(6),
            Element::L3 => Self::Button(7),
            Element::R3 => Self::Button(8),
            Element::L1 => Self::Button(9),
            Element::R1 => Self::Button(10),
            Element::DpadUp => Self::Button(11),
            Element::DpadDown => Self::Button(12),
            Element::DpadLeft => Self::Button(13),
            Element::DpadRight => Self::Button(14),
            Element::Misc1 => Self::Button(15),
            Element::Paddle1 => Self::Button(16),
            Element::Paddle2 => Self::Button(17),
            Element::Paddle3 => Self::Button(18),
            Element::Paddle4 => Self::Button(19),
            Element::Touchpad => Self::Button(20),
            Element::L2 => half(LeftTrigger, true),
            Element::R2 => half(RightTrigger, true),
            Element::LeftStick => Self::Whole(Stick::Left),
            Element::RightStick => Self::Whole(Stick::Right),
            Element::LeftStickUp => half(LeftY, false),
            Element::LeftStickDown => half(LeftY, true),
            Element::LeftStickLeft => half(LeftX, false),
            Element::LeftStickRight => half(LeftX, true),
            Element::RightStickUp => half(RightY, false),
            Element::RightStickDown => half(RightY, true),
            Element::RightStickLeft => half(RightX, false),
            Element::RightStickRight => half(RightX, true),
        }
    }

    /// The axes of a whole stick, x then y.
    pub fn stick_axes(stick: Stick) -> (Axis, Axis) {
        match stick {
            Stick::Left => (Axis::LeftX, Axis::LeftY),
            Stick::Right => (Axis::RightX, Axis::RightY),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_are_numbered_as_sdl2_numbers_them() {
        assert_eq!(Source::of(Element::South), Source::Button(0));
        assert_eq!(Source::of(Element::Start), Source::Button(6));
        assert_eq!(Source::of(Element::R1), Source::Button(10));
        assert_eq!(Source::of(Element::DpadRight), Source::Button(14));
    }

    #[test]
    fn a_trigger_is_the_positive_half_of_its_axis() {
        assert_eq!(
            Source::of(Element::R2),
            Source::Half {
                axis: Axis::RightTrigger,
                positive: true
            }
        );
        assert_eq!(Axis::RightTrigger.number(), 5);
    }

    #[test]
    fn stick_up_is_the_negative_half_of_y() {
        assert_eq!(
            Source::of(Element::LeftStickUp),
            Source::Half {
                axis: Axis::LeftY,
                positive: false
            }
        );
    }
}
