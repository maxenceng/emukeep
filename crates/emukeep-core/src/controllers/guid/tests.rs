use super::*;

/// A DS4 on USB, as SDL on Linux writes it.
const DS4_USB: &str = "030000004c050000cc09000000006800";
/// The same DS4 on Bluetooth: another bus, CRC and driver bytes.
const DS4_BLUETOOTH: &str = "050000004c050000cc09000000810000";
/// What SDL writes for a device it knows no vendor of: the bus, a CRC, then the name.
const NAME_ONLY: &str = "03000000556e6b6e6f776e2070616400";

#[test]
fn a_standard_guid_gives_its_vendor_and_product() {
    let guid = SdlGuid::parse(DS4_USB).expect("a GUID");

    assert_eq!((guid.vendor(), guid.product()), (0x054c, 0x09cc));
}

#[test]
fn the_bus_is_read_apart_from_the_vendor() {
    let usb = SdlGuid::parse(DS4_USB).expect("a GUID");
    let bluetooth = SdlGuid::parse(DS4_BLUETOOTH).expect("a GUID");

    assert_eq!((usb.bus(), bluetooth.bus()), (BUS_USB, BUS_BLUETOOTH));
    assert_eq!((bluetooth.vendor(), bluetooth.product()), (0x054c, 0x09cc));
}

#[test]
fn a_guid_made_of_a_name_holds_no_vendor() {
    let guid = SdlGuid::parse(NAME_ONLY).expect("a GUID");

    assert_eq!((guid.vendor(), guid.product()), (0, 0));
}

#[test]
fn a_virtual_joystick_keeps_its_vendor() {
    let guid = SdlGuid::parse("ff0000008e0400000b00000000000000").expect("a GUID");

    assert_eq!((guid.vendor(), guid.product()), (0x048e, 0x000b));
}

#[test]
fn upper_case_digits_read_as_lower_case_and_print_as_sdl_does() {
    let guid = SdlGuid::parse(&DS4_USB.to_uppercase()).expect("a GUID");

    assert_eq!(guid.to_hex(), DS4_USB);
}

#[test]
fn text_of_the_wrong_length_is_refused() {
    assert_eq!(SdlGuid::parse("0300"), Err(GuidError::Length { found: 4 }));
}

#[test]
fn text_with_a_character_that_is_not_hex_is_refused() {
    let text = format!("{}g", &DS4_USB[..31]);

    assert_eq!(SdlGuid::parse(&text), Err(GuidError::NotHex));
}
