//! Giving each control of a system its element for one player: the shipped defaults, then the
//! intent's layout, then the override of the pad's family (a maker's, then a model's), then the
//! override of the game. The motion source resolves the same way, from the system's default.

use std::collections::BTreeMap;

use super::default_controls;
use crate::controllers::{ConnectedPad, Family, PadType};
use crate::layout::{
    self, Element, FaceLabels, LayoutEntry, Nintendo, Override, ResolvedLayout, SystemPlan,
};

/// The layout `entry` gives a player on `pad`, as the one every game gets and one for each game
/// the layout names. A player with no pad gets no family override. `None` for a system with no
/// layout.
pub fn resolve(entry: &LayoutEntry, pad: Option<&ConnectedPad>) -> Option<SystemPlan> {
    let system = layout::system(&entry.system)?;
    let mut controls: BTreeMap<String, Element> = default_controls(system.name)?
        .into_iter()
        .map(|(name, element)| (name.to_owned(), element))
        .collect();
    if entry.nintendo == Nintendo::Labels {
        let labels = face_labels(pad);
        for control in system.controls {
            if let Some(face) = control.face {
                controls.insert(control.name.to_owned(), labels.position_of(face));
            }
        }
    }
    controls.extend(entry.controls.clone());
    // `None` leaves the emulator's motion as it is: the system has none, or neither its default
    // nor the layout names a source.
    let mut motion = entry.motion.or(layout::default_motion(system.name));
    // A maker's family applies before a model's (`054c:09cc`), so the model's wins.
    let mut families: Vec<(&String, &Override)> = entry
        .families
        .iter()
        .filter(|(name, _)| pad.is_some_and(|pad| in_family(name, pad)))
        .collect();
    families.sort_by_key(|(name, _)| name.contains(':'));
    for (_, family) in families {
        controls.extend(family.controls.clone());
        motion = family.motion.or(motion);
    }
    let resolved = |controls, motion| ResolvedLayout {
        controls,
        keep_keyboard: entry.keep_keyboard,
        motion,
    };
    let games = entry
        .games
        .iter()
        .map(|(id, own)| {
            let mut game = controls.clone();
            game.extend(own.controls.clone());
            let game_motion = own.motion.or(motion);
            (id.clone(), resolved(game, game_motion))
        })
        .collect();
    Some(SystemPlan {
        global: resolved(controls, motion),
        games,
    })
}

/// Whether `pad` is in the family the intent calls `name`.
fn in_family(name: &str, pad: &ConnectedPad) -> bool {
    Family::named(name).is_some_and(|family| family.holds(pad))
}

/// The letters on `pad`'s face buttons: what SDL printed, else what its type says. With no pad,
/// those of an Xbox pad.
fn face_labels(pad: Option<&ConnectedPad>) -> FaceLabels {
    let Some(pad) = pad else {
        return FaceLabels::XBOX;
    };
    pad.details.labels.unwrap_or(match pad.kind {
        PadType::SwitchPro | PadType::JoyConLeft | PadType::JoyConRight | PadType::JoyConPair => {
            FaceLabels::NINTENDO
        }
        _ => FaceLabels::XBOX,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::{PadDetails, SdlGuid};
    use crate::layout::Motion;

    fn pad(vendor: u16, product: u16, kind: PadType) -> ConnectedPad {
        ConnectedPad {
            order: 0,
            guid: SdlGuid::parse("030000004c050000cc09000000006800").expect("a GUID"),
            vendor,
            product,
            serial: None,
            name: "pad".to_owned(),
            kind,
            details: PadDetails::default(),
        }
    }

    fn entry(system: &str) -> LayoutEntry {
        LayoutEntry {
            system: system.to_owned(),
            ..LayoutEntry::default()
        }
    }

    fn changes<const N: usize>(controls: [(String, Element); N]) -> Override {
        Override {
            controls: controls.into(),
            motion: None,
        }
    }

    fn motion(motion: Motion) -> Override {
        Override {
            controls: BTreeMap::new(),
            motion: Some(motion),
        }
    }

    fn control(plan: &ResolvedLayout, name: &str) -> Option<Element> {
        plan.controls.get(name).copied()
    }

    #[test]
    fn a_layout_with_no_entries_is_the_systems_default() {
        let plan = resolve(&entry("ps2"), None).expect("a layout");

        assert_eq!(control(&plan.global, "cross"), Some(Element::South));
        assert_eq!(control(&plan.global, "analog"), None);
        assert!(plan.games.is_empty());
        assert!(!plan.global.keep_keyboard);
    }

    #[test]
    fn a_system_with_no_layout_resolves_to_none() {
        assert_eq!(resolve(&entry("dreamcast"), None), None);
    }

    #[test]
    fn an_entry_overrides_the_default_one_control_at_a_time() {
        let mut layout = entry("gamecube");
        layout.controls.insert("z".into(), Element::L1);

        let plan = resolve(&layout, None).expect("a layout");

        assert_eq!(control(&plan.global, "z"), Some(Element::L1));
        assert_eq!(control(&plan.global, "a"), Some(Element::South));
    }

    #[test]
    fn a_family_override_beats_the_layout_and_applies_to_a_pad_of_the_family_only() {
        let mut layout = entry("gamecube");
        layout.controls.insert("z".into(), Element::L1);
        layout.families.insert(
            "steam".into(),
            changes([("z".to_owned(), Element::Paddle1)]),
        );
        let deck = pad(0x28de, 0x1205, PadType::Steam);
        let dualshock = pad(0x054c, 0x09cc, PadType::Ps4);

        let on_deck = resolve(&layout, Some(&deck)).expect("a layout");
        let on_ds4 = resolve(&layout, Some(&dualshock)).expect("a layout");
        let nobody = resolve(&layout, None).expect("a layout");

        assert_eq!(control(&on_deck.global, "z"), Some(Element::Paddle1));
        assert_eq!(control(&on_ds4.global, "z"), Some(Element::L1));
        assert_eq!(control(&nobody.global, "z"), Some(Element::L1));
    }

    #[test]
    fn a_game_override_beats_the_family_override() {
        let mut layout = entry("gamecube");
        layout.families.insert(
            "steam".into(),
            changes([("z".to_owned(), Element::Paddle1)]),
        );
        layout
            .games
            .insert("GALE01".into(), changes([("z".to_owned(), Element::R2)]));
        let deck = pad(0x28de, 0x1205, PadType::Steam);

        let plan = resolve(&layout, Some(&deck)).expect("a layout");

        assert_eq!(control(&plan.global, "z"), Some(Element::Paddle1));
        assert_eq!(control(&plan.games["GALE01"], "z"), Some(Element::R2));
        // What the game does not override is what the family and the layout give.
        assert_eq!(control(&plan.games["GALE01"], "a"), Some(Element::South));
    }

    #[test]
    fn a_family_named_by_vendor_and_product_finds_that_model_only() {
        let mut layout = entry("gamecube");
        layout
            .families
            .insert("054c:09cc".into(), changes([("z".to_owned(), Element::L1)]));

        let ds4 = resolve(&layout, Some(&pad(0x054c, 0x09cc, PadType::Ps4))).expect("a layout");
        let ds5 = resolve(&layout, Some(&pad(0x054c, 0x0ce6, PadType::Ps5))).expect("a layout");

        assert_eq!(control(&ds4.global, "z"), Some(Element::L1));
        assert_eq!(control(&ds5.global, "z"), Some(Element::R1));
    }

    #[test]
    fn nintendo_positions_put_a_on_the_east_button_whatever_the_pad_prints() {
        let plan = resolve(
            &entry("switch"),
            Some(&pad(0x045e, 0x0b12, PadType::XboxOne)),
        )
        .expect("a layout");

        assert_eq!(control(&plan.global, "a"), Some(Element::East));
        assert_eq!(control(&plan.global, "b"), Some(Element::South));
    }

    #[test]
    fn nintendo_labels_put_a_on_the_button_the_pad_prints_an_a_on() {
        let mut layout = entry("switch");
        layout.nintendo = Nintendo::Labels;
        let xbox = pad(0x045e, 0x0b12, PadType::XboxOne);
        let switch_pro = pad(0x057e, 0x2009, PadType::SwitchPro);

        let on_xbox = resolve(&layout, Some(&xbox)).expect("a layout");
        let on_pro = resolve(&layout, Some(&switch_pro)).expect("a layout");
        let nobody = resolve(&layout, None).expect("a layout");

        assert_eq!(control(&on_xbox.global, "a"), Some(Element::South));
        assert_eq!(control(&on_xbox.global, "y"), Some(Element::North));
        // The Pro Controller prints its A on the east button, so labels and positions agree.
        assert_eq!(control(&on_pro.global, "a"), Some(Element::East));
        assert_eq!(control(&nobody.global, "a"), Some(Element::South));
    }

    #[test]
    fn labels_come_from_what_sdl_printed_when_it_said() {
        let mut layout = entry("switch");
        layout.nintendo = Nintendo::Labels;
        let mut odd = pad(0x0001, 0x0001, PadType::Standard);
        odd.details.labels = Some(FaceLabels::NINTENDO);

        let plan = resolve(&layout, Some(&odd)).expect("a layout");

        assert_eq!(control(&plan.global, "a"), Some(Element::East));
    }

    #[test]
    fn a_layout_entry_beats_the_labels_the_defaults_were_given() {
        let mut layout = entry("switch");
        layout.nintendo = Nintendo::Labels;
        layout.controls.insert("a".into(), Element::North);

        let plan = resolve(&layout, None).expect("a layout");

        assert_eq!(control(&plan.global, "a"), Some(Element::North));
    }

    #[test]
    fn keep_keyboard_is_carried_to_every_resolved_layout() {
        let mut layout = entry("ps2");
        layout.keep_keyboard = true;
        layout.games.insert("X_1".into(), Override::default());

        let plan = resolve(&layout, None).expect("a layout");

        assert!(plan.global.keep_keyboard);
        assert!(plan.games["X_1"].keep_keyboard);
    }

    #[test]
    fn a_models_family_override_beats_its_makers_whatever_the_names_sort_as() {
        let mut layout = entry("gamecube");
        layout.families.insert(
            "playstation".into(),
            changes([("z".to_owned(), Element::L1)]),
        );
        layout
            .families
            .insert("054c:09cc".into(), changes([("z".to_owned(), Element::R1)]));
        let dualshock = pad(0x054c, 0x09cc, PadType::Ps4);
        let dualsense = pad(0x054c, 0x0ce6, PadType::Ps5);

        let on_ds4 = resolve(&layout, Some(&dualshock)).expect("a layout");
        let on_ds5 = resolve(&layout, Some(&dualsense)).expect("a layout");

        assert_eq!(control(&on_ds4.global, "z"), Some(Element::R1));
        assert_eq!(control(&on_ds5.global, "z"), Some(Element::L1));
    }

    #[test]
    fn motion_defaults_to_the_pad_for_wii_u_and_switch_and_is_left_alone_elsewhere() {
        let motion_of = |system: &str| {
            resolve(&entry(system), None)
                .expect("a layout")
                .global
                .motion
        };

        assert_eq!(motion_of("wiiu"), Some(Motion::Pad));
        assert_eq!(motion_of("switch"), Some(Motion::Pad));
        assert_eq!(motion_of("wii"), None);
        assert_eq!(motion_of("3ds"), None);
        assert_eq!(motion_of("gamecube"), None);
        assert_eq!(motion_of("ps2"), None);
    }

    #[test]
    fn motion_resolves_from_the_layout_then_the_family_then_the_game() {
        let mut layout = entry("switch");
        layout.motion = Some(Motion::Dsu);
        layout.families.insert("steam".into(), motion(Motion::Pad));
        layout
            .games
            .insert("0100000000010000".into(), motion(Motion::Off));
        layout
            .games
            .insert("0100000000020000".into(), Override::default());
        let deck = pad(0x28de, 0x1205, PadType::Steam);
        let dualshock = pad(0x054c, 0x09cc, PadType::Ps4);

        let on_ds4 = resolve(&layout, Some(&dualshock)).expect("a layout");
        let on_deck = resolve(&layout, Some(&deck)).expect("a layout");

        assert_eq!(on_ds4.global.motion, Some(Motion::Dsu));
        assert_eq!(on_deck.global.motion, Some(Motion::Pad));
        assert_eq!(on_deck.games["0100000000010000"].motion, Some(Motion::Off));
        assert_eq!(on_deck.games["0100000000020000"].motion, Some(Motion::Pad));
    }
}
