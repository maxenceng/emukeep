//! The plan an adapter renders: the players in order, each with the layout of each system for
//! the pad that serves them.

use std::collections::BTreeMap;

use super::{Order, order, resolve};
use crate::controllers::Roster;
use crate::layout::{
    ConnectedFacts, HotkeySet, LayoutEntry, LayoutPlan, PlayerPad, PlayerPlan, SystemPlan,
};

/// What the plan is made from, besides the pads.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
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
            players: vec![player(0, None, None, wanted.layouts)],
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
    let placed = order(roster, &wanted.order);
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
            player(slot, Some(pad), Some(first), wanted.layouts)
        })
        .collect();
    if players.is_empty() {
        players.push(player(0, None, None, wanted.layouts));
    }
    LayoutPlan {
        connected,
        players,
        hotkeys: wanted.hotkeys.cloned(),
        docked: wanted.docked,
        warnings: placed.warnings,
    }
}

fn player(
    slot: usize,
    pad: Option<PlayerPad>,
    first: Option<&crate::controllers::ConnectedPad>,
    layouts: &[LayoutEntry],
) -> PlayerPlan {
    let systems: BTreeMap<String, SystemPlan> = layouts
        .iter()
        .filter_map(|entry| Some((entry.system.clone(), resolve(entry, first)?)))
        .collect();
    PlayerPlan { slot, pad, systems }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::{ConnectedPad, Hardware, PadDetails, PadType, SdlGuid};
    use crate::layout::Element;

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
        entry
            .families
            .insert("steam".into(), [("z".to_owned(), Element::Paddle1)].into());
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
}
