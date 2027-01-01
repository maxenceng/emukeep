use super::{Family, PhysicalPad, Roster, SdlGuid};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    Guid(SdlGuid),
    JoyConPair,
    Name(String),
    Index(usize),
    Opaque(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub named: Named,
    pub written: String,
    pub slot: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unknown {
    PadConnected,
    NoPadThere,
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Drifted {
        to: Vec<usize>,
    },
    Stale {
        repoint: Option<Vec<usize>>,
        family: Option<Family>,
    },
    Unknown(Unknown),
}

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

fn in_slot(roster: &Roster, slot: usize, family: &Family) -> Option<Vec<usize>> {
    let group = roster.groups().into_iter().nth(slot)?;
    let first = group.first()?;
    family.holds(&roster.pads()[*first]).then_some(group)
}

#[cfg(test)]
mod tests;
