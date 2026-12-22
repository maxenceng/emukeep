//! Judging one stored binding against the connected pads.
//!
//! A binding is **ok** when its stored id is the one a connected pad of the same physical pad
//! would be written as now; **drifted** when such a pad is connected but would be written another
//! way (another connection, another index); **stale** when no connected pad is that physical pad.
//! A binding whose id holds only a position, or nothing emukeep can match, is **unknown**.
//!
//! What an id looks like is the emulator's, and so is the id a pad is written as: the caller
//! hands in the second as a function from the connected pads of one physical pad to the id text
//! of its emulator, so this context names no adapter's type.
//!
//! Identical pads (the same vendor and product, no serial) share a stored id's GUID, so the
//! pad a drifted binding is moved to is the one of its player slot among them, as the index of
//! such an id is assigned in player order at launch and is not part of the pad's identity. A
//! binding of a saved profile has no slot and takes the first.

use super::{Family, PhysicalPad, Roster, SdlGuid};

/// What a stored id names of its pad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// An SDL GUID, whose vendor and product name the pad.
    Guid(SdlGuid),
    /// A left and a right Joy-Con together.
    JoyConPair,
    /// The pad's SDL name only.
    Name(String),
    /// A position among the connected pads, which names no pad.
    Index(usize),
    /// Something emukeep cannot match to a pad, with the reason.
    Opaque(String),
}

/// One stored binding, as an adapter read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub named: Named,
    /// The id as the emulator's file holds it, in the form the emulator writes it, to be compared
    /// with what a connected pad would be written as.
    pub written: String,
    /// The player slot, counted from 0, when the binding is of an active config.
    pub slot: Option<usize>,
}

/// Why a binding cannot be judged ok, drifted or stale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unknown {
    /// The binding is a position, and a pad is connected there.
    PadConnected,
    /// The binding is a position, and no pad is connected there.
    NoPadThere,
    /// The binding cannot be matched to a pad, for this reason.
    Unreadable(String),
}

/// The state of one binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    /// The same physical pad is connected: the indexes into the roster's pads of the connected
    /// pads it is made of, which the binding is rewritten to.
    Drifted {
        to: Vec<usize>,
    },
    /// No connected pad is the binding's. `repoint` is the connected pad of the same family in
    /// the binding's player slot, when there is one; a binding of a saved profile has none.
    /// `family` is the binding's, when its id names one.
    Stale {
        repoint: Option<Vec<usize>>,
        family: Option<Family>,
    },
    Unknown(Unknown),
}

/// Judges `stored` against `roster`. `produced` is the id text the emulator writes for the
/// connected pads at these indexes into the roster's pads, or `None` when it cannot write one.
pub fn judge(
    roster: &Roster,
    stored: &Stored,
    produced: &dyn Fn(&[usize]) -> Option<String>,
) -> Verdict {
    let (groups, family) = match &stored.named {
        Named::Index(index) => {
            return Verdict::Unknown(if *index < roster.pads().len() {
                Unknown::PadConnected
            } else {
                Unknown::NoPadThere
            });
        }
        Named::Opaque(reason) => return Verdict::Unknown(Unknown::Unreadable(reason.clone())),
        Named::Name(name) => (
            roster
                .pads()
                .iter()
                .enumerate()
                .filter(|(_, pad)| pad.name == *name)
                .map(|(index, _)| vec![index])
                .collect::<Vec<_>>(),
            Some(Family::of_name(name)),
        ),
        Named::JoyConPair => (
            roster.candidate_groups(&PhysicalPad::joy_con_pair(None, None)),
            Some(Family::Nintendo),
        ),
        Named::Guid(guid) => match PhysicalPad::from_guid(guid, roster.hardware()) {
            Ok(wanted) => (
                roster.candidate_groups(&wanted),
                Some(Family::of_vendor_product(guid.vendor(), guid.product())),
            ),
            Err(_) => (Vec::new(), None),
        },
    };
    if groups.is_empty() {
        let repoint = family
            .as_ref()
            .and_then(|family| in_slot(roster, stored.slot?, family));
        return Verdict::Stale { repoint, family };
    }
    if groups
        .iter()
        .any(|group| produced(group).is_some_and(|id| id == stored.written))
    {
        return Verdict::Ok;
    }
    // The pad of the binding's own player slot when it is the same physical pad, as players are
    // the physical pads in the order SDL lists them; else the identical pads are taken in player
    // order, and past the last one, the last one.
    let in_own_slot = stored
        .slot
        .and_then(|slot| roster.groups().into_iter().nth(slot))
        .filter(|group| groups.contains(group));
    let to = in_own_slot.unwrap_or_else(|| {
        let chosen = stored.slot.unwrap_or(0).min(groups.len() - 1);
        groups[chosen].clone()
    });
    Verdict::Drifted { to }
}

/// The connected pad of the player slot `slot`, when it is of `family`: players are the physical
/// pads in the order SDL lists them.
fn in_slot(roster: &Roster, slot: usize, family: &Family) -> Option<Vec<usize>> {
    let group = roster.groups().into_iter().nth(slot)?;
    let first = group.first()?;
    family.holds(&roster.pads()[*first]).then_some(group)
}

#[cfg(test)]
mod tests;
