//! The pads connected now, as physical pads.
//!
//! One physical pad may be two connected ones: a left and a right Joy-Con SDL lists apart are
//! one pad when used together. SDL does not say which left goes with which right, so they pair
//! in the order SDL lists them.

use super::{ConnectedPad, Hardware, PhysicalPad, SdlGuid, Unidentifiable};

/// One physical pad and the connected pads it is made of.
#[derive(Debug, Clone)]
struct Group {
    pad: PhysicalPad,
    /// Indexes into the roster's pads.
    members: Vec<usize>,
}

/// What SDL enumerated, grouped into physical pads.
#[derive(Debug, Clone)]
pub struct Roster {
    pads: Vec<ConnectedPad>,
    groups: Vec<Group>,
    hardware: Hardware,
}

impl Roster {
    pub fn new(pads: Vec<ConnectedPad>, hardware: &Hardware) -> Self {
        let indexes = |is_kind: fn(u16, u16) -> bool| -> Vec<usize> {
            pads.iter()
                .enumerate()
                .filter(|(_, pad)| is_kind(pad.vendor, pad.product))
                .map(|(index, _)| index)
                .collect()
        };
        let lefts = indexes(PhysicalPad::is_left_joy_con);
        let rights = indexes(PhysicalPad::is_right_joy_con);
        // The i-th left goes with the i-th right; the ones left over are alone.
        let pairs: Vec<(usize, usize)> = lefts.into_iter().zip(rights).collect();
        let mut groups = Vec::new();
        for (index, pad) in pads.iter().enumerate() {
            match pairs
                .iter()
                .find(|(left, right)| index == *left || index == *right)
            {
                // A pair is listed where its first Joy-Con is.
                Some(&(left, right)) if index == left.min(right) => groups.push(Group {
                    pad: PhysicalPad::joy_con_pair(
                        pads[left].serial.as_deref(),
                        pads[right].serial.as_deref(),
                    ),
                    members: vec![left.min(right), left.max(right)],
                }),
                Some(_) => {}
                None => groups.extend(single(index, pad, hardware)),
            }
        }
        Self {
            pads,
            groups,
            hardware: *hardware,
        }
    }

    /// The machine the roster was made on.
    pub fn hardware(&self) -> &Hardware {
        &self.hardware
    }

    /// Every connected pad, in the order SDL listed them.
    pub fn pads(&self) -> &[ConnectedPad] {
        &self.pads
    }

    /// The physical pads, each once; a connected pad that names no vendor is none.
    pub fn physical_pads(&self) -> Vec<&PhysicalPad> {
        self.groups.iter().map(|group| &group.pad).collect()
    }

    /// The connected pads that are the physical pad `wanted`: every one, when `wanted` has no
    /// serial and several connected pads share its vendor and product. A single Joy-Con is also
    /// found inside a pair, as that side alone: an emulator that reads the sides apart binds each
    /// by its own id while both are in hand. In enumeration order.
    pub fn candidates(&self, wanted: &PhysicalPad) -> Vec<&ConnectedPad> {
        let mut members: Vec<usize> = self
            .candidate_groups(wanted)
            .into_iter()
            .flatten()
            .collect();
        members.sort_unstable();
        members.into_iter().map(|index| &self.pads[index]).collect()
    }

    /// The physical pads `wanted` is, each as the indexes into [`Roster::pads`] of the connected
    /// pads it is made of: a pair of Joy-Cons together, a single Joy-Con found inside a pair as
    /// that side alone. Listed in the order SDL lists the pads.
    pub fn candidate_groups(&self, wanted: &PhysicalPad) -> Vec<Vec<usize>> {
        let mut found = Vec::new();
        for group in &self.groups {
            if group.pad.is_same_pad(wanted) {
                found.push(group.members.clone());
            } else if group.pad.is_joy_con_pair() && !wanted.is_joy_con_pair() {
                found.extend(
                    group
                        .members
                        .iter()
                        .copied()
                        .filter(|&index| {
                            self.pads[index]
                                .physical(&self.hardware)
                                .is_ok_and(|side| side.is_same_pad(wanted))
                        })
                        .map(|index| vec![index]),
                );
            }
        }
        found.sort();
        found
    }

    /// Every physical pad as the indexes into [`Roster::pads`] of the connected pads it is made
    /// of, in the order SDL lists them: a pair of Joy-Cons together. A connected pad that names
    /// no vendor is in none.
    pub fn groups(&self) -> Vec<Vec<usize>> {
        self.groups
            .iter()
            .map(|group| group.members.clone())
            .collect()
    }

    /// The connected pads a binding's GUID names, or why it names none: it is a name only.
    pub fn candidates_for_guid(
        &self,
        guid: &SdlGuid,
    ) -> Result<Vec<&ConnectedPad>, Unidentifiable> {
        let wanted = PhysicalPad::from_guid(guid, &self.hardware)?;
        Ok(self.candidates(&wanted))
    }
}

fn single(index: usize, pad: &ConnectedPad, hardware: &Hardware) -> Option<Group> {
    Some(Group {
        pad: pad.physical(hardware).ok()?,
        members: vec![index],
    })
}

#[cfg(test)]
mod tests;
