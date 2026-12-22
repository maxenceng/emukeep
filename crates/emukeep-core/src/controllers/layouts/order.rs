//! Which pad is which player.
//!
//! Under Steam the players are in the order of Steam Input's slots. Otherwise the external pads
//! come before the built-in one, so a Deck with a pad plugged in plays with the pad as player 1
//! and keeps its own controls as player 2. A forced order (`players` in the intent, or
//! `EMUKEEP_PLAYER1`) names families, and the first pad of each comes first, in that order.

use crate::controllers::{ConnectedPad, Family, Roster};

/// The most players an emulator is given.
pub const MAX_PLAYERS: usize = 4;

const VALVE: u16 = 0x28de;
const DECK_BUILT_IN: u16 = 0x1205;
const STEAM_VIRTUAL: u16 = 0x11ff;

/// How the players are to be ordered.
#[derive(Debug, Clone, Copy)]
pub struct Order<'a> {
    /// Whether the run is under Steam, where the order is the Steam Input slots'.
    pub under_steam: bool,
    /// The families the order is forced to, as the intent names them: one per player, the first
    /// being player 1. Empty when the order is not forced.
    pub forced: &'a [String],
}

/// The players, each as the connected pads that serve it (indexes into the roster's pads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Players {
    pub players: Vec<Vec<usize>>,
    /// What was found that the run goes on despite.
    pub warnings: Vec<String>,
}

/// Whether `pad` is the Deck's own: its built-in pad, or on a Deck Steam's virtual pad, which is
/// that pad.
pub fn is_built_in(pad: &ConnectedPad, roster: &Roster) -> bool {
    pad.vendor == VALVE
        && (pad.product == DECK_BUILT_IN
            || (pad.product == STEAM_VIRTUAL && roster.hardware().is_steam_deck()))
}

/// Whether the run is under Steam: Steam said so in the environment (`steam_env`, its
/// `SteamVirtualGamepadInfo`), or one of the pads listed is Steam's virtual pad.
pub fn under_steam(roster: Option<&Roster>, steam_env: bool) -> bool {
    steam_env
        || roster.is_some_and(|roster| {
            roster
                .pads()
                .iter()
                .any(|pad| pad.vendor == VALVE && pad.product == STEAM_VIRTUAL)
        })
}

/// The forced order: the family `player1` (`EMUKEEP_PLAYER1`) names as player 1, then the
/// intent's `players` without their first mention of that family, which would be a second player
/// of it. A `player1` that names no family is left out, with the reason as the warning.
pub fn forced_order(player1: Option<&str>, players: &[String]) -> (Vec<String>, Option<String>) {
    let mut forced: Vec<String> = players.to_vec();
    let Some(first) = player1.filter(|name| !name.is_empty()) else {
        return (forced, None);
    };
    if let Some(problem) = crate::layout::family_problem(first) {
        return (
            forced,
            Some(format!("EMUKEEP_PLAYER1 is left out: {problem}")),
        );
    }
    if let Some(at) = forced.iter().position(|name| name == first) {
        forced.remove(at);
    }
    forced.insert(0, first.to_owned());
    (forced, None)
}

/// The players of `roster`, at most four, in the order `how` says.
pub fn order(roster: &Roster, how: &Order<'_>) -> Players {
    let pads = roster.pads();
    let mut groups = roster.groups();
    // A pad that names no vendor is in no group; it is a pad of its own all the same.
    for index in 0..pads.len() {
        if !groups.iter().flatten().any(|member| *member == index) {
            groups.push(vec![index]);
        }
    }
    groups.sort_by_key(|members| members[0]);
    let built_in = |members: &[usize]| {
        members
            .iter()
            .any(|member| is_built_in(&pads[*member], roster))
    };
    if how.under_steam {
        // Pads with no slot come after those with one, in the order SDL listed them.
        groups.sort_by_key(|members| {
            members
                .iter()
                .filter_map(|member| pads[*member].details.player_index)
                .min()
                .unwrap_or(u32::MAX)
        });
    } else {
        groups.sort_by_key(|members| built_in(members));
    }

    let mut warnings = Vec::new();
    let mut players: Vec<Vec<usize>> = Vec::new();
    for name in how.forced {
        let found = Family::named(name).and_then(|family| {
            groups
                .iter()
                .position(|members| members.iter().any(|m| family.holds(&pads[*m])))
        });
        match found {
            Some(at) => players.push(groups.remove(at)),
            None => warnings.push(format!(
                "the players name `{name}` but no pad of that family is connected: it is skipped"
            )),
        }
    }
    players.extend(groups);
    if players.len() > MAX_PLAYERS {
        warnings.push(format!(
            "{} pads are connected: only the first {MAX_PLAYERS} are players",
            players.len()
        ));
        players.truncate(MAX_PLAYERS);
    }
    Players { players, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::{Hardware, PadDetails, PadType, SdlGuid};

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

    fn ds4(order: usize) -> ConnectedPad {
        pad(order, 0x054c, 0x09cc, PadType::Ps4)
    }

    fn deck(order: usize) -> ConnectedPad {
        pad(order, 0x28de, 0x1205, PadType::Steam)
    }

    fn xbox(order: usize) -> ConnectedPad {
        pad(order, 0x045e, 0x0b12, PadType::XboxOne)
    }

    fn players(pads: Vec<ConnectedPad>, steam: bool, forced: &[&str]) -> Players {
        let forced: Vec<String> = forced.iter().map(|name| (*name).to_owned()).collect();
        let roster = Roster::new(pads, &Hardware::steam_deck());
        order(
            &roster,
            &Order {
                under_steam: steam,
                forced: &forced,
            },
        )
    }

    #[test]
    fn external_pads_come_before_the_built_in_one() {
        // SDL lists the Deck's own pad first.
        let found = players(vec![deck(0), ds4(1)], false, &[]);

        assert_eq!(found.players, [vec![1], vec![0]]);
        assert!(found.warnings.is_empty());
    }

    #[test]
    fn pads_of_one_kind_keep_the_order_sdl_listed_them_in() {
        let found = players(vec![xbox(0), ds4(1), xbox(2)], false, &[]);

        assert_eq!(found.players, [vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn under_steam_the_players_follow_the_steam_input_slots() {
        let mut first = ds4(0);
        first.details.player_index = Some(1);
        let mut second = xbox(1);
        second.details.player_index = Some(0);
        let unslotted = deck(2);

        let found = players(vec![first, second, unslotted], true, &[]);

        assert_eq!(found.players, [vec![1], vec![0], vec![2]]);
    }

    #[test]
    fn a_forced_order_puts_the_named_families_first_in_the_order_named() {
        let found = players(
            vec![deck(0), xbox(1), ds4(2)],
            false,
            &["playstation", "steam"],
        );

        assert_eq!(found.players, [vec![2], vec![0], vec![1]]);
        assert!(found.warnings.is_empty());
    }

    #[test]
    fn a_family_named_with_no_pad_connected_is_skipped_with_a_warning() {
        let found = players(vec![xbox(0)], false, &["nintendo", "xbox"]);

        assert_eq!(found.players, [vec![0]]);
        assert_eq!(found.warnings.len(), 1);
        assert!(
            found.warnings[0].contains("`nintendo`"),
            "{:?}",
            found.warnings
        );
    }

    #[test]
    fn a_family_named_twice_gets_its_second_pad_second() {
        let found = players(
            vec![xbox(0), ds4(1), ds4(2)],
            false,
            &["playstation", "playstation"],
        );

        assert_eq!(found.players, [vec![1], vec![2], vec![0]]);
    }

    #[test]
    fn an_empty_forced_order_forces_nothing() {
        let found = players(vec![deck(0), ds4(1)], false, &[]);

        assert_eq!(found.players, [vec![1], vec![0]]);
    }

    #[test]
    fn a_fifth_pad_is_not_a_player_and_the_run_says_so() {
        let found = players(vec![ds4(0), ds4(1), ds4(2), ds4(3), ds4(4)], false, &[]);

        assert_eq!(found.players.len(), 4);
        assert_eq!(found.players[3], [3]);
        assert_eq!(found.warnings.len(), 1);
        assert!(found.warnings[0].contains("5 pads"), "{:?}", found.warnings);
    }

    #[test]
    fn no_pad_is_no_player() {
        let found = players(Vec::new(), false, &["xbox"]);

        assert!(found.players.is_empty());
        assert_eq!(found.warnings.len(), 1);
    }

    #[test]
    fn a_left_and_a_right_joy_con_are_one_player() {
        let left = pad(0, 0x057e, 0x2006, PadType::JoyConLeft);
        let right = pad(1, 0x057e, 0x2007, PadType::JoyConRight);

        let found = players(vec![left, right, ds4(2)], false, &[]);

        assert_eq!(found.players, [vec![0, 1], vec![2]]);
    }

    #[test]
    fn on_a_deck_steams_virtual_pad_is_the_built_in_one() {
        let virtual_pad = pad(0, 0x28de, 0x11ff, PadType::Unknown);

        let found = players(vec![virtual_pad, ds4(1)], false, &[]);

        assert_eq!(found.players, [vec![1], vec![0]]);
    }

    #[test]
    fn player1_replaces_the_first_mention_of_its_family_and_comes_first() {
        let players: Vec<String> = ["playstation", "steam"].map(str::to_owned).to_vec();

        let (forced, warning) = forced_order(Some("steam"), &players);

        assert_eq!(forced, ["steam", "playstation"]);
        assert_eq!(warning, None);
        assert_eq!(forced_order(None, &players).0, players);
        assert_eq!(forced_order(Some(""), &players).0, players);
    }

    #[test]
    fn a_player1_that_is_no_family_is_left_out_naming_the_valid_ones() {
        let (forced, warning) = forced_order(Some("playstaion"), &[]);

        assert!(forced.is_empty());
        let warning = warning.expect("a warning");
        assert!(
            warning.contains("`playstaion`") && warning.contains("playstation, xbox"),
            "{warning}"
        );
    }

    #[test]
    fn steam_in_the_environment_or_its_virtual_pad_listed_is_under_steam() {
        let plain = Roster::new(vec![ds4(0)], &Hardware::steam_deck());
        let virtual_pad = Roster::new(
            vec![pad(0, 0x28de, 0x11ff, PadType::Xbox360)],
            &Hardware::steam_deck(),
        );

        assert!(under_steam(Some(&plain), true));
        assert!(!under_steam(Some(&plain), false));
        assert!(under_steam(Some(&virtual_pad), false));
        assert!(!under_steam(None, false));
    }
}
