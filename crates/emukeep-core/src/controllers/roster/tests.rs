use super::*;
use crate::controllers::PadType;

fn guid(bus: u16, vendor: u16, product: u16) -> SdlGuid {
    let mut bytes = [0u8; 16];
    bytes[0..2].copy_from_slice(&bus.to_le_bytes());
    bytes[4..6].copy_from_slice(&vendor.to_le_bytes());
    bytes[8..10].copy_from_slice(&product.to_le_bytes());
    SdlGuid::from_bytes(bytes)
}

fn connected(order: usize, vendor: u16, product: u16, serial: Option<&str>) -> ConnectedPad {
    ConnectedPad {
        order,
        guid: guid(0x03, vendor, product),
        vendor,
        product,
        serial: serial.map(str::to_owned),
        name: format!("pad {order}"),
        kind: PadType::Unknown,
        details: Default::default(),
    }
}

fn orders(found: Vec<&ConnectedPad>) -> Vec<usize> {
    found.into_iter().map(|pad| pad.order).collect()
}

const SONY: u16 = 0x054c;
const DS4: u16 = 0x09cc;
const NINTENDO: u16 = 0x057e;

#[test]
fn a_guid_without_a_serial_names_every_connected_pad_of_its_vendor_and_product() {
    let roster = Roster::new(
        vec![
            connected(0, SONY, DS4, Some("aa:aa")),
            connected(1, 0x045e, 0x028e, None),
            connected(2, SONY, DS4, Some("bb:bb")),
        ],
        &Hardware::other(),
    );

    // Over Bluetooth, which the connected pads are not.
    let found = roster.candidates_for_guid(&guid(0x05, SONY, DS4));

    assert_eq!(orders(found.expect("an identifiable id")), [0, 2]);
}

#[test]
fn a_guid_of_another_product_names_no_connected_pad() {
    let roster = Roster::new(vec![connected(0, SONY, DS4, None)], &Hardware::other());

    let found = roster.candidates_for_guid(&guid(0x03, SONY, 0x0ce6));

    assert!(found.expect("an identifiable id").is_empty());
}

#[test]
fn a_name_only_guid_matches_nothing_and_says_it_cannot() {
    let roster = Roster::new(vec![connected(0, SONY, DS4, None)], &Hardware::other());
    let name_only = SdlGuid::parse("03000000556e6b6e6f776e2070616400").expect("a GUID");

    assert_eq!(roster.candidates_for_guid(&name_only), Err(Unidentifiable));
}

#[test]
fn a_connected_pad_with_no_vendor_is_no_one_s_candidate() {
    let roster = Roster::new(vec![connected(0, 0, 0, None)], &Hardware::other());

    assert!(roster.physical_pads().is_empty());
}

#[test]
fn a_left_and_a_right_joy_con_make_one_pad_found_by_the_pairs_guid() {
    let roster = Roster::new(
        vec![
            connected(0, NINTENDO, 0x2006, Some("l1")),
            connected(1, NINTENDO, 0x2007, Some("r1")),
        ],
        &Hardware::other(),
    );

    assert_eq!(roster.physical_pads().len(), 1);
    let found = roster.candidates_for_guid(&guid(0x03, NINTENDO, 0x2008));
    assert_eq!(orders(found.expect("an identifiable id")), [0, 1]);
}

#[test]
fn a_joy_con_in_a_pair_is_found_by_its_own_guid_as_that_side_alone() {
    let roster = Roster::new(
        vec![
            connected(0, NINTENDO, 0x2006, None),
            connected(1, NINTENDO, 0x2007, None),
        ],
        &Hardware::other(),
    );

    let left = roster.candidates_for_guid(&guid(0x03, NINTENDO, 0x2006));
    let right = roster.candidates_for_guid(&guid(0x05, NINTENDO, 0x2007));

    assert_eq!(orders(left.expect("an identifiable id")), [0]);
    assert_eq!(orders(right.expect("an identifiable id")), [1]);
}

#[test]
fn a_lone_joy_con_is_a_pad_of_its_own_and_not_the_pair() {
    let roster = Roster::new(
        vec![connected(0, NINTENDO, 0x2006, None)],
        &Hardware::other(),
    );

    let left = roster.candidates_for_guid(&guid(0x03, NINTENDO, 0x2006));
    let pair = roster.candidates_for_guid(&guid(0x03, NINTENDO, 0x2008));

    assert_eq!(orders(left.expect("an identifiable id")), [0]);
    assert!(pair.expect("an identifiable id").is_empty());
}

#[test]
fn joy_cons_pair_in_enumeration_order_and_the_odd_one_stays_alone() {
    let roster = Roster::new(
        vec![
            connected(0, NINTENDO, 0x2006, Some("l1")),
            connected(1, NINTENDO, 0x2006, Some("l2")),
            connected(2, NINTENDO, 0x2007, Some("r1")),
        ],
        &Hardware::other(),
    );

    let pairs = roster.candidates_for_guid(&guid(0x03, NINTENDO, 0x2008));
    let lefts = roster.candidates_for_guid(&guid(0x03, NINTENDO, 0x2006));

    // The first left pairs with the right; the second stays alone.
    assert_eq!(orders(pairs.expect("an identifiable id")), [0, 2]);
    assert_eq!(roster.physical_pads().len(), 2);
    // A left's id names every left, the paired one as that side alone.
    assert_eq!(orders(lefts.expect("an identifiable id")), [0, 1]);
}

#[test]
fn on_a_deck_the_virtual_pad_is_a_candidate_of_the_built_in_pads_binding() {
    let roster = Roster::new(
        vec![connected(0, 0x28de, 0x11ff, None)],
        &Hardware::steam_deck(),
    );

    let found = roster.candidates_for_guid(&guid(0x03, 0x28de, 0x1205));

    assert_eq!(orders(found.expect("an identifiable id")), [0]);
}

#[test]
fn elsewhere_the_virtual_pad_is_not_a_candidate_of_the_built_in_pads_binding() {
    let roster = Roster::new(vec![connected(0, 0x28de, 0x11ff, None)], &Hardware::other());

    let found = roster.candidates_for_guid(&guid(0x03, 0x28de, 0x1205));

    assert!(found.expect("an identifiable id").is_empty());
}

#[test]
fn candidate_groups_keep_a_pair_together_and_find_a_side_of_it_alone() {
    let roster = Roster::new(
        vec![
            connected(0, NINTENDO, 0x2006, None),
            connected(1, NINTENDO, 0x2007, None),
            connected(2, SONY, DS4, None),
        ],
        &Hardware::other(),
    );
    let wanted =
        |product| PhysicalPad::from_guid(&guid(0x03, NINTENDO, product), &Hardware::other());

    let pair = roster.candidate_groups(&wanted(0x2008).expect("a pair"));
    let left = roster.candidate_groups(&wanted(0x2006).expect("a left"));

    assert_eq!(pair, [vec![0, 1]]);
    assert_eq!(left, [vec![0]]);
    assert_eq!(roster.groups(), [vec![0, 1], vec![2]]);
}

#[test]
fn candidate_groups_of_identical_pads_are_one_each_in_listing_order() {
    let roster = Roster::new(
        vec![connected(0, SONY, DS4, None), connected(1, SONY, DS4, None)],
        &Hardware::other(),
    );
    let wanted = PhysicalPad::from_guid(&guid(0x05, SONY, DS4), &Hardware::other()).expect("a pad");

    assert_eq!(roster.candidate_groups(&wanted), [vec![0], vec![1]]);
}
