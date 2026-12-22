use super::*;
use crate::controllers::{ConnectedPad, SdlGuid};

fn pad(vendor: u16, product: u16, name: &str, kind: PadType) -> ConnectedPad {
    ConnectedPad {
        order: 0,
        guid: SdlGuid::from_bytes([0; 16]),
        vendor,
        product,
        serial: None,
        name: name.to_owned(),
        kind,
        details: Default::default(),
    }
}

#[test]
fn the_pad_types_of_one_maker_are_one_family() {
    let family = |kind| Family::of_pad(&pad(1, 1, "pad", kind));

    assert_eq!(family(PadType::Ps3), Family::PlayStation);
    assert_eq!(family(PadType::Ps4), Family::PlayStation);
    assert_eq!(family(PadType::Ps5), Family::PlayStation);
    assert_eq!(family(PadType::Xbox360), Family::Xbox);
    assert_eq!(family(PadType::XboxOne), Family::Xbox);
    assert_eq!(family(PadType::SwitchPro), Family::Nintendo);
    assert_eq!(family(PadType::JoyConLeft), Family::Nintendo);
    assert_eq!(family(PadType::JoyConRight), Family::Nintendo);
    assert_eq!(family(PadType::JoyConPair), Family::Nintendo);
    assert_eq!(family(PadType::GameCube), Family::Nintendo);
    assert_eq!(family(PadType::Steam), Family::Steam);
}

#[test]
fn a_pad_of_no_maker_group_is_a_family_of_its_own() {
    let generic = pad(0x2dc8, 0x3106, "8BitDo Pro 2", PadType::Standard);
    let other = pad(0x2dc8, 0x6001, "8BitDo SN30", PadType::Standard);

    assert_ne!(Family::of_pad(&generic), Family::of_pad(&other));
    assert!(Family::of_pad(&generic).holds(&generic));
    assert!(!Family::of_pad(&generic).holds(&other));
}

#[test]
fn an_unknown_generic_pad_is_a_family_of_its_own() {
    let unknown = pad(0x1234, 0x5678, "Generic", PadType::Unknown);

    assert_eq!(
        Family::of_pad(&unknown),
        Family::of_vendor_product(0x1234, 0x5678)
    );
}

#[test]
fn a_stored_id_is_put_in_a_family_by_its_vendor() {
    assert_eq!(
        Family::of_vendor_product(0x054c, 0x09cc),
        Family::PlayStation
    );
    assert_eq!(Family::of_vendor_product(0x045e, 0x028e), Family::Xbox);
    assert_eq!(Family::of_vendor_product(0x057e, 0x2009), Family::Nintendo);
    assert_eq!(Family::of_vendor_product(0x28de, 0x1205), Family::Steam);
}

#[test]
fn a_stored_family_holds_a_connected_pad_of_a_third_party_type_in_its_group() {
    // A third-party pad SDL types as an Xbox One pad is in the family of a stored Microsoft id.
    let clone = pad(0x0e6f, 0x02a4, "PDP Pad", PadType::XboxOne);

    assert!(Family::of_vendor_product(0x045e, 0x02ea).holds(&clone));
}

#[test]
fn a_stored_third_party_id_is_a_family_of_its_own_even_when_sdl_types_the_pad_as_a_makers() {
    // Connected, a Hori pad SDL types as a PS4 pad is PlayStation, so a stale DualShock binding
    // finds it. Its own stored id holds no type, so it finds that model only, not a DualShock.
    let hori = pad(0x0f0d, 0x00ee, "HORIPAD mini4", PadType::Ps4);
    let dualshock = pad(0x054c, 0x09cc, "PS4 Controller", PadType::Ps4);
    let stored_hori = Family::of_vendor_product(0x0f0d, 0x00ee);

    assert!(Family::of_vendor_product(0x054c, 0x09cc).holds(&hori));
    assert_eq!(stored_hori, Family::Other("0f0d:00ee".to_owned()));
    assert!(stored_hori.holds(&hori));
    assert!(!stored_hori.holds(&dualshock));
}

#[test]
fn a_pad_name_is_put_in_a_family_by_the_maker_it_names() {
    assert_eq!(Family::of_name("PS4 Controller"), Family::PlayStation);
    assert_eq!(
        Family::of_name("DualSense Wireless Controller"),
        Family::PlayStation
    );
    assert_eq!(Family::of_name("Xbox Series X Controller"), Family::Xbox);
    assert_eq!(
        Family::of_name("Nintendo Switch Pro Controller"),
        Family::Nintendo
    );
    assert_eq!(Family::of_name("Steam Deck Controller"), Family::Steam);
    let own = pad(0x2dc8, 0x3106, "8BitDo Pro 2", PadType::Standard);
    assert!(Family::of_name("8bitdo pro 2").holds(&own));
    assert!(!Family::of_name("8BitDo SN30").holds(&own));
}

#[test]
fn every_maker_the_intent_may_name_is_a_maker_family_here() {
    for name in crate::layout::FAMILIES {
        let family = Family::named(name);
        assert!(
            family.is_some() && !matches!(family, Some(Family::Other(_))),
            "`{name}` is a family the intent names but not a maker here"
        );
    }
}
