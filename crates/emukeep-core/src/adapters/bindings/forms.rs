//! The id each emulator writes for a connected pad.
//!
//! Where the form changes with the version of the install, the adapter chooses it from the
//! [`IdForm`](crate::adapters::version::IdForm)s of its version tables ([`IdRules`](crate::adapters::IdRules)).

use super::PadFacts;
use super::ids::{hex, zero_crc};

/// How an install writes a controller's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ControllerIdForm {
    /// Cemu: `<index>_<GUID>`, the whole GUID SDL writes.
    CemuUuid,
    /// Dolphin: `SDL/<index>/<name>`, the index among the pads of that name.
    DolphinDevice,
    /// Eden: `guid:<GUID with the CRC zeroed>,port:<index>`.
    EdenParam,
    /// Azahar: `guid:<GUID>,port:<index>`, the whole GUID SDL2 writes.
    AzaharParam,
    /// Ryubing on SDL3 (from 1.4): `<index>-<GUID, CRC zeroed, in .NET's layout>`.
    RyubingSdl3,
    /// Ryubing on SDL2 (1.3.x): the same, with the third group's bytes the other way round, which
    /// differs only for a GUID that holds a name and no vendor.
    RyubingSdl2,
}

/// The id `form` writes for the connected pads at `members` of `pads`, which lists every
/// connected pad in the order SDL listed them. `None` for a form that binds one pad, given none
/// or several, a member that is not a pad, or a pair that is not a left and a right Joy-Con.
pub fn written(form: ControllerIdForm, pads: &[PadFacts], members: &[usize]) -> Option<String> {
    match (form, members) {
        (ControllerIdForm::RyubingSdl3 | ControllerIdForm::RyubingSdl2, [left, right]) => {
            let (left, right) = if is_right_joy_con(pads.get(*left)?) {
                (*right, *left)
            } else {
                (*left, *right)
            };
            (is_joy_con(pads.get(left)?, JOY_CON_LEFT)
                && is_joy_con(pads.get(right)?, JOY_CON_RIGHT))
            .then(|| {
                Some(format!(
                    "{}_{}",
                    ryubing(form, pads, left)?,
                    ryubing(form, pads, right)?
                ))
            })?
        }
        (_, [member]) => one(form, pads, *member),
        _ => None,
    }
}

fn one(form: ControllerIdForm, pads: &[PadFacts], member: usize) -> Option<String> {
    let pad = pads.get(member)?;
    let before =
        |same: &dyn Fn(&PadFacts) -> bool| pads[..member].iter().filter(|p| same(p)).count();
    Some(match form {
        ControllerIdForm::CemuUuid => {
            format!(
                "{}_{}",
                before(&|other| other.guid == pad.guid),
                hex(&pad.guid)
            )
        }
        ControllerIdForm::DolphinDevice => {
            format!(
                "SDL/{}/{}",
                before(&|other| other.name == pad.name),
                pad.name
            )
        }
        ControllerIdForm::EdenParam => {
            let guid = zero_crc(pad.guid);
            format!(
                "guid:{},port:{}",
                hex(&guid),
                before(&|other| zero_crc(other.guid) == guid)
            )
        }
        ControllerIdForm::AzaharParam => format!(
            "guid:{},port:{}",
            hex(&pad.guid),
            before(&|other| other.guid == pad.guid)
        ),
        ControllerIdForm::RyubingSdl3 | ControllerIdForm::RyubingSdl2 => {
            ryubing(form, pads, member)?
        }
    })
}

/// Ryubing's id of one connected pad: the index is the number of pads before it whose GUID,
/// once its CRC is zeroed, is the same.
fn ryubing(form: ControllerIdForm, pads: &[PadFacts], member: usize) -> Option<String> {
    let pad = pads.get(member)?;
    let guid = zero_crc(pad.guid);
    let index = pads[..member]
        .iter()
        .filter(|other| zero_crc(other.guid) == guid)
        .count();
    let s = hex(&guid);
    // `b2b3 b1b0 - b5b4 - b6b7 - b8b9 - b10..b15`, `b6b7` as `b7b6` on SDL2.
    let third = if form == ControllerIdForm::RyubingSdl2 {
        format!("{}{}", &s[14..16], &s[12..14])
    } else {
        s[12..16].to_owned()
    };
    Some(format!(
        "{index}-{}{}{}-{}{}-{third}-{}-{}",
        &s[4..8],
        &s[2..4],
        &s[0..2],
        &s[10..12],
        &s[8..10],
        &s[16..20],
        &s[20..32],
    ))
}

const NINTENDO: [u8; 2] = [0x7e, 0x05];
const JOY_CON_LEFT: [u8; 2] = [0x06, 0x20];
const JOY_CON_RIGHT: [u8; 2] = [0x07, 0x20];

fn is_joy_con(pad: &PadFacts, side: [u8; 2]) -> bool {
    pad.guid[4..6] == NINTENDO && pad.guid[8..10] == side
}

fn is_right_joy_con(pad: &PadFacts) -> bool {
    is_joy_con(pad, JOY_CON_RIGHT)
}
