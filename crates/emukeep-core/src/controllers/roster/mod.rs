use super::{ConnectedPad, Hardware, PhysicalPad, SdlGuid, Unidentifiable};

#[derive(Debug, Clone)]
struct Group {
    pad: PhysicalPad,
    members: Vec<usize>,
}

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
        let pairs: Vec<(usize, usize)> = lefts.into_iter().zip(rights).collect();
        let mut groups = Vec::new();
        for (index, pad) in pads.iter().enumerate() {
            match pairs
                .iter()
                .find(|(left, right)| index == *left || index == *right)
            {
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

    pub fn hardware(&self) -> &Hardware {
        &self.hardware
    }

    pub fn pads(&self) -> &[ConnectedPad] {
        &self.pads
    }

    pub fn physical_pads(&self) -> Vec<&PhysicalPad> {
        self.groups.iter().map(|group| &group.pad).collect()
    }

    pub fn candidates(&self, wanted: &PhysicalPad) -> Vec<&ConnectedPad> {
        let mut members: Vec<usize> = self
            .candidate_groups(wanted)
            .into_iter()
            .flatten()
            .collect();
        members.sort_unstable();
        members.into_iter().map(|index| &self.pads[index]).collect()
    }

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

    pub fn groups(&self) -> Vec<Vec<usize>> {
        self.groups
            .iter()
            .map(|group| group.members.clone())
            .collect()
    }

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
