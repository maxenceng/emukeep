//! The plan an adapter renders: the players in order, each with the layout of each system for
//! the pad that serves them.

use std::collections::BTreeMap;

use super::order::MAX_PLAYERS;
use super::{Order, order, resolve};
use crate::controllers::Roster;
use crate::layout::{
    ConnectedFacts, HotkeySet, LayoutEntry, LayoutPlan, Motion, PlayerPad, PlayerPlan, SystemPlan,
};

/// What the plan is made from, besides the pads.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    /// The target the plan is for, as the warnings name it.
    pub target: &'a str,
    /// The layouts the intent has, one per system.
    pub layouts: &'a [LayoutEntry],
    /// The hotkeys, as the intent has them over the defaults; `None` when it asks for none.
    pub hotkeys: Option<&'a HotkeySet>,
    pub order: Order<'a>,
    pub docked: bool,
}

/// The plan for `roster`, the pads one install of an emulator sees; `None` when they could not be
/// listed. With no pad, or none listed, the plan has one player with no pad, so the emulators
/// that bind by position are still given their layout.
pub fn plan(roster: Option<&Roster>, wanted: &Wanted<'_>) -> LayoutPlan {
    let Some(roster) = roster else {
        return LayoutPlan {
            connected: Vec::new(),
            players: vec![player(0, None, None, wanted, &mut Vec::new())],
            absent: Vec::new(),
            hotkeys: wanted.hotkeys.cloned(),
            docked: wanted.docked,
            warnings: Vec::new(),
        };
    };
    let connected = roster
        .pads()
        .iter()
        .map(|pad| ConnectedFacts {
            guid: pad.guid.bytes(),
            name: pad.name.clone(),
            order: pad.order,
            labels: pad.details.labels,
            mapping: pad.details.mapping.clone(),
        })
        .collect();
    let mut placed = order(roster, &wanted.order);
    let mut warnings = std::mem::take(&mut placed.warnings);
    let mut players: Vec<PlayerPlan> = placed
        .players
        .iter()
        .enumerate()
        .map(|(slot, members)| {
            let first = &roster.pads()[members[0]];
            let pad = PlayerPad {
                members: members.clone(),
                builtin: super::order::is_built_in(first, roster),
            };
            player(slot, Some(pad), Some(first), wanted, &mut warnings)
        })
        .collect();
    // Before the player with no pad is added: with no pad there is nothing to tell a slot by.
    let absent = if players.is_empty() {
        Vec::new()
    } else {
        (players.len()..MAX_PLAYERS).collect()
    };
    if players.is_empty() {
        players.push(player(0, None, None, wanted, &mut warnings));
    }
    LayoutPlan {
        connected,
        players,
        absent,
        hotkeys: wanted.hotkeys.cloned(),
        docked: wanted.docked,
        warnings,
    }
}

/// Player `slot`'s plan, on `pad` whose first member is `first`. A layout whose motion would read
/// a pad SDL reads no sensor on leaves the emulator's motion alone, with a warning in `warnings`.
fn player(
    slot: usize,
    pad: Option<PlayerPad>,
    first: Option<&crate::controllers::ConnectedPad>,
    wanted: &Wanted<'_>,
    warnings: &mut Vec<String>,
) -> PlayerPlan {
    let mut systems: BTreeMap<String, SystemPlan> = wanted
        .layouts
        .iter()
        .filter_map(|entry| Some((entry.system.clone(), resolve(entry, first)?)))
        .collect();
    if let Some(first) = first.filter(|first| first.details.sensors == Some(false)) {
        for (system, plan) in &mut systems {
            let mut left = false;
            for layout in std::iter::once(&mut plan.global).chain(plan.games.values_mut()) {
                if layout.motion == Some(Motion::Pad) {
                    layout.motion = None;
                    left = true;
                }
            }
            if left {
                warnings.push(format!(
                    "the pad of player {} ({}) has no motion sensor SDL can read: the {system} motion of {} is left as it is for that player",
                    slot + 1,
                    first.name,
                    wanted.target
                ));
            }
        }
    }
    let handheld = slot == 0 && !wanted.docked && pad.as_ref().is_some_and(|pad| pad.builtin);
    PlayerPlan {
        slot,
        pad,
        handheld,
        systems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::{ConnectedPad, Hardware, PadDetails, PadType, SdlGuid};
    use crate::layout::{Element, Override};

    fn pad(order: usize, vendor: u16, product: u16, kind: PadType) -> ConnectedPad {
        ConnectedPad {
            order,
            guid: SdlGuid::parse("030000004c050000cc09000000006800").expect("a GUID"),
            vendor,
            product,
            serial: None,
            name: format!("pad {order}"),
            kind,
            details: PadDetails::default(),
        }
    }

    fn wanted(layouts: &[LayoutEntry]) -> Wanted<'_> {
        Wanted {
            target: "dolphin",
            layouts,
            hotkeys: None,
            order: Order {
                under_steam: false,
                forced: &[],
            },
            docked: false,
        }
    }

    fn gamecube() -> Vec<LayoutEntry> {
        let mut entry = LayoutEntry {
            system: "gamecube".to_owned(),
            ..LayoutEntry::default()
        };
        entry.families.insert(
            "steam".into(),
            Override {
                controls: [("z".to_owned(), Element::Paddle1)].into(),
                motion: None,
            },
        );
        vec![entry]
    }

    #[test]
    fn with_no_pad_listed_there_is_one_player_with_no_pad_and_the_default_layout() {
        for roster in [None, Some(Roster::new(Vec::new(), &Hardware::other()))] {
            let layouts = gamecube();

            let plan = plan(roster.as_ref(), &wanted(&layouts));

            assert_eq!(plan.players.len(), 1);
            assert_eq!(plan.players[0].pad, None);
            assert_eq!(
                plan.players[0].systems["gamecube"].global.controls["z"],
                Element::R1
            );
            assert!(plan.connected.is_empty());
        }
    }

    #[test]
    fn the_slots_no_connected_pad_fills_are_absent_and_none_are_when_no_pad_is_known() {
        let roster = |count| {
            Roster::new(
                (0..count)
                    .map(|n| pad(n, 0x054c, 0x09cc, PadType::Ps4))
                    .collect(),
                &Hardware::other(),
            )
        };
        let layouts = gamecube();
        let absent = |roster: Option<Roster>| plan(roster.as_ref(), &wanted(&layouts)).absent;

        assert_eq!(absent(Some(roster(1))), [1, 2, 3]);
        assert_eq!(absent(Some(roster(3))), [3]);
        assert!(absent(Some(roster(4))).is_empty());
        assert!(absent(Some(roster(5))).is_empty());
        assert!(absent(Some(roster(0))).is_empty());
        assert!(absent(None).is_empty());
    }

    #[test]
    fn each_player_gets_the_layout_of_their_own_pad_and_the_built_in_one_is_marked() {
        let roster = Roster::new(
            vec![
                pad(0, 0x28de, 0x1205, PadType::Steam),
                pad(1, 0x054c, 0x09cc, PadType::Ps4),
            ],
            &Hardware::steam_deck(),
        );
        let layouts = gamecube();

        let plan = plan(Some(&roster), &wanted(&layouts));

        assert_eq!(plan.connected.len(), 2);
        let players = &plan.players;
        assert_eq!(
            players[0].pad.as_ref().map(|p| p.members.clone()),
            Some(vec![1])
        );
        assert_eq!(players[0].pad.as_ref().map(|p| p.builtin), Some(false));
        assert_eq!(players[1].pad.as_ref().map(|p| p.builtin), Some(true));
        assert_eq!(
            players[0].systems["gamecube"].global.controls["z"],
            Element::R1
        );
        assert_eq!(
            players[1].systems["gamecube"].global.controls["z"],
            Element::Paddle1
        );
    }

    #[test]
    fn player_one_on_the_decks_own_pad_is_handheld_only_when_undocked() {
        let deck_alone = Roster::new(
            vec![pad(0, 0x28de, 0x1205, PadType::Steam)],
            &Hardware::steam_deck(),
        );
        let with_ds4 = Roster::new(
            vec![
                pad(0, 0x28de, 0x1205, PadType::Steam),
                pad(1, 0x054c, 0x09cc, PadType::Ps4),
            ],
            &Hardware::steam_deck(),
        );
        let layouts = gamecube();
        let mut docked = wanted(&layouts);
        docked.docked = true;

        let undocked = plan(Some(&deck_alone), &wanted(&layouts));
        let on_tv = plan(Some(&deck_alone), &docked);
        let external_first = plan(Some(&with_ds4), &wanted(&layouts));

        assert!(undocked.players[0].handheld);
        assert!(!on_tv.players[0].handheld);
        assert!(!external_first.players[0].handheld);
        assert!(!external_first.players[1].handheld, "only player 1 is");
    }

    #[test]
    fn a_pad_with_no_sensor_leaves_the_motion_alone_with_a_warning_naming_the_target() {
        let mut sensorless = pad(0, 0x054c, 0x09cc, PadType::Ps4);
        sensorless.details.sensors = Some(false);
        let mut unknown = pad(0, 0x054c, 0x09cc, PadType::Ps4);
        unknown.details.sensors = None;
        let layouts = vec![LayoutEntry {
            system: "wiiu".to_owned(),
            ..LayoutEntry::default()
        }];

        let left = plan(
            Some(&Roster::new(vec![sensorless], &Hardware::other())),
            &wanted(&layouts),
        );
        let read = plan(
            Some(&Roster::new(vec![unknown], &Hardware::other())),
            &wanted(&layouts),
        );

        assert_eq!(left.players[0].systems["wiiu"].global.motion, None);
        assert!(
            left.warnings
                .iter()
                .any(|w| w.contains("the wiiu motion of dolphin is left as it is")),
            "{:?}",
            left.warnings
        );
        assert_eq!(
            read.players[0].systems["wiiu"].global.motion,
            Some(Motion::Pad),
            "a pad SDL could not say about is taken to have sensors"
        );
    }
}
