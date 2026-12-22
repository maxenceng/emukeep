//! The layouts and hotkeys emukeep ships: what a system's pad does when the intent says nothing.
//!
//! The face buttons of the Nintendo systems follow positions: the emulated A is the button on the
//! right, as on the pad it copies. A DualShock's cross is the south button, so the emulated B is
//! the cross. The GameCube and the Wii remote have layouts of their own, made for a pad with a
//! right stick and shoulder buttons.

use std::collections::BTreeMap;

use crate::layout::{Element, Hotkey, HotkeySet};

use Element::*;

const DPAD: [(&str, Element); 4] = [
    ("dpad_up", DpadUp),
    ("dpad_down", DpadDown),
    ("dpad_left", DpadLeft),
    ("dpad_right", DpadRight),
];

const CLASSIC_DPAD: [(&str, Element); 4] = [
    ("classic_dpad_up", DpadUp),
    ("classic_dpad_down", DpadDown),
    ("classic_dpad_left", DpadLeft),
    ("classic_dpad_right", DpadRight),
];

/// The face buttons of a Nintendo pad by position, and the shoulders and triggers on the same
/// places the DualShock has them.
const NINTENDO_FACES: [(&str, Element); 4] = [("a", East), ("b", South), ("x", North), ("y", West)];

const GAMECUBE: &[(&str, Element)] = &[
    ("a", South),
    ("b", West),
    ("x", East),
    ("y", North),
    ("z", R1),
    ("start", Start),
    ("l", L2),
    ("r", R2),
    ("main_stick", LeftStick),
    ("c_stick", RightStick),
    ("main_stick_modifier", L3),
];

const WII: &[(&str, Element)] = &[
    ("a", South),
    ("b", R2),
    ("one", West),
    ("two", East),
    ("minus", Back),
    ("plus", Start),
    ("home", Guide),
    ("shake", R1),
    ("pointer", RightStick),
    ("pointer_recenter", R3),
    ("nunchuk_c", L1),
    ("nunchuk_z", L2),
    ("nunchuk_stick", LeftStick),
    ("nunchuk_shake", North),
    ("classic_a", East),
    ("classic_b", South),
    ("classic_x", North),
    ("classic_y", West),
    ("classic_zl", L2),
    ("classic_zr", R2),
    ("classic_l", L1),
    ("classic_r", R1),
    ("classic_minus", Back),
    ("classic_plus", Start),
    ("classic_home", Guide),
    ("classic_left_stick", LeftStick),
    ("classic_right_stick", RightStick),
];

const WIIU: &[(&str, Element)] = &[
    ("l", L1),
    ("r", R1),
    ("zl", L2),
    ("zr", R2),
    ("plus", Start),
    ("minus", Back),
    ("left_stick_click", L3),
    ("right_stick_click", R3),
    ("left_stick", LeftStick),
    ("right_stick", RightStick),
];

const SWITCH: &[(&str, Element)] = &[
    ("l", L1),
    ("r", R1),
    ("zl", L2),
    ("zr", R2),
    ("plus", Start),
    ("minus", Back),
    ("home", Guide),
    ("left_stick_click", L3),
    ("right_stick_click", R3),
    ("left_stick", LeftStick),
    ("right_stick", RightStick),
];

const THREE_DS: &[(&str, Element)] = &[
    ("l", L1),
    ("r", R1),
    ("zl", L2),
    ("zr", R2),
    ("start", Start),
    ("select", Back),
    ("home", Guide),
    ("circle_pad", LeftStick),
    ("c_stick", RightStick),
];

const PLAYSTATION: &[(&str, Element)] = &[
    ("cross", South),
    ("circle", East),
    ("square", West),
    ("triangle", North),
    ("l1", L1),
    ("r1", R1),
    ("l2", L2),
    ("r2", R2),
    ("l3", L3),
    ("r3", R3),
    ("select", Back),
    ("start", Start),
    ("left_stick", LeftStick),
    ("right_stick", RightStick),
];

const RETROPAD: &[(&str, Element)] = &[
    ("l", L1),
    ("r", R1),
    ("l2", L2),
    ("r2", R2),
    ("l3", L3),
    ("r3", R3),
    ("select", Back),
    ("start", Start),
    ("left_stick", LeftStick),
    ("right_stick", RightStick),
];

/// The controls of `system` that its default layout binds, with the element each is bound to, as
/// positions. `None` for a system with no layout.
pub fn default_controls(system: &str) -> Option<BTreeMap<&'static str, Element>> {
    let nintendo = |own: &'static [(&'static str, Element)]| {
        DPAD.iter()
            .chain(&NINTENDO_FACES)
            .chain(own)
            .copied()
            .collect()
    };
    Some(match system {
        "gamecube" => DPAD.iter().chain(GAMECUBE).copied().collect(),
        "wii" => DPAD
            .iter()
            .chain(&CLASSIC_DPAD)
            .chain(WII)
            .copied()
            .collect(),
        "wiiu" => nintendo(WIIU),
        "switch" => nintendo(SWITCH),
        "3ds" => nintendo(THREE_DS),
        "ps1" => DPAD
            .iter()
            .chain(PLAYSTATION)
            .chain(&[("analog", Guide)])
            .copied()
            .collect(),
        "ps2" => DPAD.iter().chain(PLAYSTATION).copied().collect(),
        "retropad" => nintendo(RETROPAD),
        _ => return None,
    })
}

/// The hotkeys as EmuDeck sets them: the Share button (`back`) with Options, R3, R1, L1 or R2,
/// and Options (`start`) with R1 or L1 for the slots.
pub fn default_hotkeys() -> HotkeySet {
    HotkeySet::new(BTreeMap::from([
        (Hotkey::Quit, vec![Back, Start]),
        (Hotkey::Menu, vec![Back, R3]),
        (Hotkey::SaveState, vec![Back, R1]),
        (Hotkey::LoadState, vec![Back, L1]),
        (Hotkey::NextSlot, vec![Start, R1]),
        (Hotkey::PreviousSlot, vec![Start, L1]),
        (Hotkey::FastForward, vec![Back, R2]),
    ]))
}

/// The hotkeys with the combos the intent sets in place of the defaults.
pub fn hotkeys(overrides: &BTreeMap<Hotkey, Vec<Element>>) -> HotkeySet {
    let mut combos: BTreeMap<Hotkey, Vec<Element>> = Hotkey::ALL
        .into_iter()
        .filter_map(|hotkey| Some((hotkey, default_hotkeys().combo(hotkey)?.to_vec())))
        .collect();
    combos.extend(overrides.clone());
    HotkeySet::new(combos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, SYSTEMS};

    #[test]
    fn every_system_ships_a_default_layout_of_controls_it_has() {
        for system in SYSTEMS {
            let defaults = default_controls(system.name)
                .unwrap_or_else(|| panic!("{} ships no default layout", system.name));
            for (control, element) in &defaults {
                let found = system
                    .control(control)
                    .unwrap_or_else(|| panic!("{} has no control {control}", system.name));
                assert_eq!(
                    layout::element_problem(found, *element),
                    None,
                    "{}.{control}",
                    system.name
                );
            }
        }
    }

    #[test]
    fn every_control_but_the_ones_a_system_leaves_unbound_has_a_default() {
        for system in SYSTEMS {
            let defaults = default_controls(system.name).expect("a default layout");
            let unbound: Vec<_> = system
                .controls
                .iter()
                .filter(|control| !defaults.contains_key(control.name))
                .map(|control| control.name)
                .collect();
            let allowed: &[&str] = match system.name {
                "ps2" => &["analog"],
                _ => &[],
            };
            assert_eq!(unbound, allowed, "{}", system.name);
        }
    }

    #[test]
    fn a_combo_the_intent_sets_replaces_the_default_of_that_action_only() {
        let set = hotkeys(&BTreeMap::from([(Hotkey::Quit, vec![Back, Guide])]));

        assert_eq!(set.combo(Hotkey::Quit), Some(&[Back, Guide][..]));
        assert_eq!(set.combo(Hotkey::Menu), Some(&[Back, R3][..]));
    }

    #[test]
    fn the_hotkeys_are_the_emudeck_combos_for_every_action() {
        let set = default_hotkeys();

        for hotkey in Hotkey::ALL {
            assert!(set.combo(hotkey).is_some(), "{}", hotkey.name());
        }
        assert_eq!(set.combo(Hotkey::Quit), Some(&[Back, Start][..]));
        assert_eq!(set.combo(Hotkey::FastForward), Some(&[Back, R2][..]));
    }
}
