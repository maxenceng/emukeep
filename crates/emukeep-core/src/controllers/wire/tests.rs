use super::*;
use crate::layout::FaceLabels;

fn pad(order: usize, serial: Option<&str>, name: &str) -> ConnectedPad {
    ConnectedPad {
        order,
        guid: SdlGuid::parse("030000004c050000cc09000000006800").expect("a GUID"),
        vendor: 0x054c,
        product: 0x09cc,
        serial: serial.map(str::to_owned),
        name: name.to_owned(),
        kind: PadType::Ps4,
        details: Default::default(),
    }
}

#[test]
fn what_is_printed_reads_back_whole() {
    let pads = vec![
        pad(0, Some("aa:bb:cc"), "Wireless Controller"),
        pad(1, None, "A \"quoted\"\\ name ✓"),
    ];

    let (library, read) = read_output(&output("/app/lib/libSDL3.so.0", &pads)).expect("output");

    assert_eq!(library, "/app/lib/libSDL3.so.0");
    assert_eq!(read, pads);
}

#[test]
fn no_pads_is_an_empty_list() {
    let (_, read) = read_output(&output("x", &[])).expect("output");

    assert!(read.is_empty());
}

#[test]
fn output_that_is_not_json_is_refused() {
    assert!(read_output("flatpak: error: no such app").is_err());
}

#[test]
fn a_pad_missing_a_field_is_refused_naming_it() {
    for field in [
        "order", "guid", "vendor", "product", "serial", "name", "type",
    ] {
        let text = output("x", &[pad(0, None, "n")]);
        let broken = text.replace(&format!("\"{field}\":"), "\"other\":");

        let err = read_output(&broken).expect_err(field);

        assert!(err.contains(field), "{field}: {err}");
    }
}

#[test]
fn a_vendor_too_large_for_sixteen_bits_is_refused() {
    let text = output("x", &[pad(0, None, "n")]).replace("\"vendor\":1356", "\"vendor\":70000");

    assert!(read_output(&text).is_err());
}

#[test]
fn a_type_that_is_not_known_is_refused() {
    let text = output("x", &[pad(0, None, "n")]).replace("\"ps4\"", "\"ps9\"");

    assert!(read_output(&text).expect_err("a type").contains("ps9"));
}

#[test]
fn a_guid_that_is_not_one_is_refused() {
    let text = output("x", &[pad(0, None, "n")]).replace("030000004c", "xx0000004c");

    assert!(read_output(&text).expect_err("a GUID").contains("guid"));
}

#[test]
fn every_pad_type_reads_back_as_itself() {
    for kind in TYPES {
        assert_eq!(type_from_id(type_id(kind)), Some(kind));
    }
}

#[test]
fn the_details_sdl_gives_a_pad_read_back_whole() {
    let mut detailed = pad(0, None, "Wireless Controller");
    detailed.details = PadDetails {
        player_index: Some(2),
        mapping: Some("0300,PS4 Controller,a:b0,dpup:h0.1,".to_owned()),
        labels: Some(FaceLabels::NINTENDO),
        sensors: Some(false),
    };

    let (_, read) = read_output(&output("x", std::slice::from_ref(&detailed))).expect("output");

    assert_eq!(read, [detailed]);
}

#[test]
fn a_pad_written_before_the_details_existed_reads_with_none() {
    let text = output("x", &[pad(0, None, "n")]);
    let older = text
        .replace(",\"player_index\":null", "")
        .replace(",\"mapping\":null", "")
        .replace(",\"labels\":null", "");
    assert!(!older.contains("mapping"), "{older}");

    let (_, read) = read_output(&older).expect("output");

    assert_eq!(read[0].details, PadDetails::default());
}
