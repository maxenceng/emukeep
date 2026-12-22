use super::*;
use crate::controllers::{ConnectedPad, Hardware, PadType, Roster, SdlGuid};

const SONY: u16 = 0x054c;
const DS4: u16 = 0x09cc;
const XBOX: u16 = 0x045e;
const NINTENDO: u16 = 0x057e;

fn guid(bus: u16, vendor: u16, product: u16) -> SdlGuid {
    let mut bytes = [0u8; 16];
    bytes[0..2].copy_from_slice(&bus.to_le_bytes());
    bytes[4..6].copy_from_slice(&vendor.to_le_bytes());
    bytes[8..10].copy_from_slice(&product.to_le_bytes());
    SdlGuid::from_bytes(bytes)
}

fn pad(order: usize, vendor: u16, product: u16, name: &str, kind: PadType) -> ConnectedPad {
    ConnectedPad {
        order,
        guid: guid(0x03, vendor, product),
        vendor,
        product,
        serial: None,
        name: name.to_owned(),
        kind,
        details: Default::default(),
    }
}

fn ds4(order: usize) -> ConnectedPad {
    pad(order, SONY, DS4, "PS4 Controller", PadType::Ps4)
}

fn xbox(order: usize) -> ConnectedPad {
    pad(order, XBOX, 0x028e, "Xbox 360 Controller", PadType::Xbox360)
}

fn roster(pads: Vec<ConnectedPad>) -> Roster {
    Roster::new(pads, &Hardware::other())
}

/// What an emulator writes for a group: `id-` and the orders joined.
fn produced(members: &[usize]) -> Option<String> {
    Some(format!(
        "id-{}",
        members
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("+")
    ))
}

fn stored(named: Named, written: &str, slot: Option<usize>) -> Stored {
    Stored {
        named,
        written: written.to_owned(),
        slot,
    }
}

fn by_guid(vendor: u16, product: u16, written: &str, slot: Option<usize>) -> Stored {
    stored(Named::Guid(guid(0x05, vendor, product)), written, slot)
}

#[test]
fn a_binding_that_reads_as_the_pad_writes_now_is_ok() {
    let roster = roster(vec![ds4(0)]);

    let verdict = judge(&roster, &by_guid(SONY, DS4, "id-0", Some(0)), &produced);

    assert_eq!(verdict, Verdict::Ok);
}

#[test]
fn a_binding_of_a_connected_pad_under_another_id_is_drifted_to_that_pad() {
    let roster = roster(vec![xbox(0), ds4(1)]);

    let verdict = judge(&roster, &by_guid(SONY, DS4, "id-old", Some(0)), &produced);

    assert_eq!(verdict, Verdict::Drifted { to: vec![1] });
}

#[test]
fn a_binding_of_a_pad_not_connected_is_stale() {
    let roster = roster(vec![xbox(0)]);

    let verdict = judge(&roster, &by_guid(SONY, DS4, "id-old", None), &produced);

    assert_eq!(
        verdict,
        Verdict::Stale {
            repoint: None,
            family: Some(Family::PlayStation)
        }
    );
}

#[test]
fn a_stale_binding_in_a_slot_is_pointed_at_the_pad_of_the_same_family_in_that_slot() {
    let roster = roster(vec![xbox(0), ds4(1)]);

    let verdict = judge(
        &roster,
        &by_guid(SONY, 0x0ce6, "id-old", Some(1)),
        &produced,
    );

    assert_eq!(
        verdict,
        Verdict::Stale {
            repoint: Some(vec![1]),
            family: Some(Family::PlayStation)
        }
    );
}

#[test]
fn a_stale_binding_stays_stale_when_the_pad_in_its_slot_is_of_another_family() {
    let roster = roster(vec![xbox(0), ds4(1)]);

    let verdict = judge(
        &roster,
        &by_guid(SONY, 0x0ce6, "id-old", Some(0)),
        &produced,
    );

    assert_eq!(
        verdict,
        Verdict::Stale {
            repoint: None,
            family: Some(Family::PlayStation)
        }
    );
}

#[test]
fn a_stale_binding_stays_stale_when_its_slot_is_past_the_last_pad() {
    let roster = roster(vec![ds4(0)]);

    // Slot 1 is the second player, and one pad is connected: the slot index equals the count.
    let verdict = judge(
        &roster,
        &by_guid(SONY, 0x0ce6, "id-old", Some(1)),
        &produced,
    );

    assert!(matches!(verdict, Verdict::Stale { repoint: None, .. }));
}

#[test]
fn a_stale_binding_in_a_profile_is_never_pointed_anywhere() {
    let roster = roster(vec![ds4(0)]);

    let verdict = judge(&roster, &by_guid(SONY, 0x0ce6, "id-old", None), &produced);

    assert!(matches!(verdict, Verdict::Stale { repoint: None, .. }));
}

#[test]
fn a_stale_binding_with_no_pad_connected_has_nothing_to_point_at() {
    let roster = roster(Vec::new());

    let verdict = judge(&roster, &by_guid(SONY, DS4, "id-old", Some(0)), &produced);

    assert!(matches!(verdict, Verdict::Stale { repoint: None, .. }));
}

#[test]
fn an_id_that_names_only_a_pad_is_stale_and_has_no_family() {
    let roster = roster(vec![ds4(0)]);
    let name_only = SdlGuid::parse("03000000556e6b6e6f776e2070616400").expect("a GUID");

    let verdict = judge(
        &roster,
        &stored(Named::Guid(name_only), "id-old", Some(0)),
        &produced,
    );

    assert_eq!(
        verdict,
        Verdict::Stale {
            repoint: None,
            family: None
        }
    );
}

#[test]
fn the_second_of_two_identical_pads_is_ok_when_its_own_id_is_stored() {
    let roster = roster(vec![ds4(0), ds4(1)]);

    let verdict = judge(&roster, &by_guid(SONY, DS4, "id-1", Some(0)), &produced);

    assert_eq!(verdict, Verdict::Ok);
}

#[test]
fn a_drifted_binding_of_identical_pads_goes_to_the_pad_of_its_slot() {
    let roster = roster(vec![ds4(0), ds4(1)]);

    let second = judge(&roster, &by_guid(SONY, DS4, "id-old", Some(1)), &produced);
    let profile = judge(&roster, &by_guid(SONY, DS4, "id-old", None), &produced);
    let past = judge(&roster, &by_guid(SONY, DS4, "id-old", Some(5)), &produced);

    assert_eq!(second, Verdict::Drifted { to: vec![1] });
    assert_eq!(profile, Verdict::Drifted { to: vec![0] });
    // Past the last identical pad, the last one: its index is assigned in player order.
    assert_eq!(past, Verdict::Drifted { to: vec![1] });
}

#[test]
fn a_drifted_binding_of_identical_pads_behind_another_pad_goes_to_the_pad_of_its_slot() {
    let roster = roster(vec![xbox(0), ds4(1), ds4(2)]);

    let second = judge(&roster, &by_guid(SONY, DS4, "id-old", Some(1)), &produced);
    let third = judge(&roster, &by_guid(SONY, DS4, "id-old", Some(2)), &produced);

    assert_eq!(second, Verdict::Drifted { to: vec![1] });
    assert_eq!(third, Verdict::Drifted { to: vec![2] });
}

#[test]
fn a_joy_con_pair_binding_is_drifted_to_both_sides_and_a_side_binding_to_that_side() {
    let roster = roster(vec![
        pad(0, NINTENDO, 0x2006, "Joy-Con (L)", PadType::JoyConLeft),
        pad(1, NINTENDO, 0x2007, "Joy-Con (R)", PadType::JoyConRight),
    ]);

    let pair = judge(
        &roster,
        &stored(Named::JoyConPair, "id-old", Some(0)),
        &produced,
    );
    let left = judge(
        &roster,
        &by_guid(NINTENDO, 0x2006, "id-old", Some(0)),
        &produced,
    );

    assert_eq!(pair, Verdict::Drifted { to: vec![0, 1] });
    assert_eq!(left, Verdict::Drifted { to: vec![0] });
}

#[test]
fn a_pair_binding_with_one_joy_con_connected_is_stale_in_the_nintendo_family() {
    let roster = roster(vec![pad(
        0,
        NINTENDO,
        0x2006,
        "Joy-Con (L)",
        PadType::JoyConLeft,
    )]);

    let verdict = judge(
        &roster,
        &stored(Named::JoyConPair, "id-old", Some(0)),
        &produced,
    );

    assert_eq!(
        verdict,
        Verdict::Stale {
            repoint: Some(vec![0]),
            family: Some(Family::Nintendo)
        }
    );
}

#[test]
fn a_binding_by_name_is_judged_among_the_pads_of_that_name() {
    let roster = roster(vec![xbox(0), ds4(1), ds4(2)]);

    let ok = judge(
        &roster,
        &stored(Named::Name("PS4 Controller".to_owned()), "id-2", Some(0)),
        &produced,
    );
    let drifted = judge(
        &roster,
        &stored(Named::Name("PS4 Controller".to_owned()), "id-9", Some(1)),
        &produced,
    );
    let stale = judge(
        &roster,
        &stored(
            Named::Name("Xbox Series X Controller".to_owned()),
            "id-9",
            Some(0),
        ),
        &produced,
    );

    assert_eq!(ok, Verdict::Ok);
    // Player 2 is the first PS4 pad, behind the Xbox one.
    assert_eq!(drifted, Verdict::Drifted { to: vec![1] });
    assert_eq!(
        stale,
        Verdict::Stale {
            repoint: Some(vec![0]),
            family: Some(Family::Xbox)
        }
    );
}

#[test]
fn a_bare_index_is_unknown_and_says_whether_a_pad_is_connected_there() {
    let roster = roster(vec![ds4(0), xbox(1)]);

    let last = judge(&roster, &stored(Named::Index(1), "", Some(1)), &produced);
    let past = judge(&roster, &stored(Named::Index(2), "", Some(2)), &produced);

    assert_eq!(last, Verdict::Unknown(Unknown::PadConnected));
    assert_eq!(past, Verdict::Unknown(Unknown::NoPadThere));
}

#[test]
fn an_id_emukeep_cannot_read_is_unknown_with_its_reason() {
    let roster = roster(vec![ds4(0)]);

    let verdict = judge(
        &roster,
        &stored(Named::Opaque("not an SDL device".to_owned()), "", None),
        &produced,
    );

    assert_eq!(
        verdict,
        Verdict::Unknown(Unknown::Unreadable("not an SDL device".to_owned()))
    );
}
