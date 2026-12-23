use std::borrow::Borrow;
use std::path::Path;

use crate::adapters::Host;

use super::*;

fn guid(bus: u16, vendor: u16, product: u16) -> SdlGuid {
    let mut bytes = [0u8; 16];
    bytes[0..2].copy_from_slice(&bus.to_le_bytes());
    bytes[4..6].copy_from_slice(&vendor.to_le_bytes());
    bytes[8..10].copy_from_slice(&product.to_le_bytes());
    // Version and driver bytes, which differ per connection.
    bytes[12..14].copy_from_slice(&(bus * 7).to_le_bytes());
    bytes[14] = if bus == 5 { b'h' } else { 0 };
    SdlGuid::from_bytes(bytes)
}

fn pad(bus: u16, vendor: u16, product: u16, hardware: &Hardware) -> PhysicalPad {
    PhysicalPad::from_guid(&guid(bus, vendor, product), hardware).expect("an identifiable pad")
}

fn machine(product_name: Option<&str>) -> Hardware {
    Hardware::of(&Host {
        product_name: product_name.map(str::to_owned),
        board_vendor: Some("Valve".to_owned()),
        ..Host::at(Path::new("/home/user"))
    })
}

fn same(one: impl Borrow<PhysicalPad>, other: impl Borrow<PhysicalPad>) {
    let (one, other) = (one.borrow(), other.borrow());
    assert!(one.is_same_pad(other), "{one:?} is {other:?}");
}

fn different(one: impl Borrow<PhysicalPad>, other: impl Borrow<PhysicalPad>) {
    let (one, other) = (one.borrow(), other.borrow());
    assert!(!one.is_same_pad(other), "{one:?} is not {other:?}");
}

fn elsewhere() -> Hardware {
    Hardware::other()
}

const SONY: u16 = 0x054c;
const DS4: u16 = 0x09cc;

#[test]
fn a_ds4_over_usb_and_over_bluetooth_is_the_same_pad() {
    let usb = pad(0x03, SONY, DS4, &elsewhere());
    let bluetooth = pad(0x05, SONY, DS4, &elsewhere());

    same(&usb, &bluetooth);
}

#[test]
fn the_same_vendor_with_another_product_is_another_pad() {
    let ds4 = pad(0x03, SONY, DS4, &elsewhere());
    let dualsense = pad(0x03, SONY, 0x0ce6, &elsewhere());

    different(&ds4, &dualsense);
}

#[test]
fn another_vendor_with_the_same_product_is_another_pad() {
    different(
        pad(0x03, SONY, DS4, &elsewhere()),
        pad(0x03, 0x045e, DS4, &elsewhere()),
    );
}

#[test]
fn two_pads_with_different_serials_are_different_pads() {
    let one = PhysicalPad::new(SONY, DS4, Some("aa:bb"), &elsewhere()).expect("a pad");
    let other = PhysicalPad::new(SONY, DS4, Some("cc:dd"), &elsewhere()).expect("a pad");

    different(&one, &other);
}

#[test]
fn two_pads_with_the_same_serial_are_the_same_pad() {
    let one = PhysicalPad::new(SONY, DS4, Some("aa:bb"), &elsewhere()).expect("a pad");
    let other = PhysicalPad::new(SONY, DS4, Some("aa:bb"), &elsewhere()).expect("a pad");

    same(&one, &other);
}

#[test]
fn a_serial_is_compared_only_when_both_sides_have_one() {
    let connected = PhysicalPad::new(SONY, DS4, Some("aa:bb"), &elsewhere()).expect("a pad");
    // What a binding's GUID decodes to: it carries no serial.
    let binding = pad(0x03, SONY, DS4, &elsewhere());

    same(&binding, &connected);
    same(&connected, &binding);
}

#[test]
fn a_name_only_guid_is_the_same_pad_as_nothing_and_says_so() {
    let name_only = SdlGuid::parse("03000000556e6b6e6f776e2070616400").expect("a GUID");

    let err = PhysicalPad::from_guid(&name_only, &elsewhere()).expect_err("no vendor");

    assert!(matches!(err, Unidentifiable));
    assert!(err.to_string().contains("names no vendor"), "{err}");
}

#[test]
fn vendor_zero_is_refused_whatever_the_product() {
    assert!(matches!(
        PhysicalPad::new(0, 0x1234, None, &elsewhere()),
        Err(Unidentifiable)
    ));
}

#[test]
fn the_decks_built_in_pad_and_steams_virtual_pad_are_one_pad_on_a_deck() {
    let deck = machine(Some("Jupiter"));

    same(
        pad(0x03, 0x28de, 0x1205, &deck),
        pad(0x03, 0x28de, 0x11ff, &deck),
    );
}

#[test]
fn an_oled_deck_counts_as_a_deck_too() {
    let deck = machine(Some("Galileo"));

    same(
        pad(0x03, 0x28de, 0x1205, &deck),
        pad(0x03, 0x28de, 0x11ff, &deck),
    );
}

#[test]
fn elsewhere_the_built_in_pad_and_the_virtual_pad_differ() {
    for product in [Some("B550M Phantom Gaming 4"), Some("Jupiter2"), None] {
        let hardware = machine(product);

        assert!(
            !pad(0x03, 0x28de, 0x1205, &hardware)
                .is_same_pad(&pad(0x03, 0x28de, 0x11ff, &hardware)),
            "{product:?}"
        );
    }
}

#[test]
fn a_deck_does_not_make_another_steam_pad_the_same() {
    let deck = machine(Some("Jupiter"));

    different(
        pad(0x03, 0x28de, 0x1205, &deck),
        pad(0x03, 0x28de, 0x1102, &deck),
    );
}

const NINTENDO: u16 = 0x057e;
const LEFT: u16 = 0x2006;
const RIGHT: u16 = 0x2007;

#[test]
fn a_pair_of_joy_cons_is_one_pad_and_a_lone_one_is_not_that_pad() {
    let pair = PhysicalPad::joy_con_pair(Some("l1"), Some("r1"));
    let left = pad(0x03, NINTENDO, LEFT, &elsewhere());
    let right = pad(0x03, NINTENDO, RIGHT, &elsewhere());

    different(&pair, &left);
    different(&pair, &right);
    different(&left, &right);
}

#[test]
fn a_pair_is_identified_by_both_of_its_joy_cons() {
    let pair = PhysicalPad::joy_con_pair(Some("l1"), Some("r1"));

    same(&pair, PhysicalPad::joy_con_pair(Some("l1"), Some("r1")));
    different(&pair, PhysicalPad::joy_con_pair(Some("l1"), Some("r2")));
    different(&pair, PhysicalPad::joy_con_pair(Some("l2"), Some("r1")));
}

#[test]
fn a_pair_without_serials_is_every_pair() {
    let any = PhysicalPad::joy_con_pair(None, None);

    same(&any, PhysicalPad::joy_con_pair(Some("l1"), Some("r1")));
}

#[test]
fn the_guid_sdl_gives_a_combined_pair_is_a_pair() {
    let combined = pad(0x03, NINTENDO, 0x2008, &elsewhere());

    same(&combined, PhysicalPad::joy_con_pair(Some("l1"), Some("r1")));
}
