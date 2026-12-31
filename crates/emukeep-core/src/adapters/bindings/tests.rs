use std::fs;

use super::forms::{ControllerIdForm, written};
use super::ids::{hex, zero_crc};
use super::*;

#[test]
fn an_ini_line_is_read_with_its_section_key_and_the_bytes_of_its_value() {
    let text = b"; a comment\r\n[GCPad1]\r\nDevice = SDL/0/PS4 Controller \r\n# another\r\n[Wiimote1]\r\nSource=1\r\n";

    let found = lines(text);

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].section, "GCPad1");
    assert_eq!(found[0].key, "Device");
    assert_eq!(&text[found[0].value.clone()], b"SDL/0/PS4 Controller");
    assert_eq!(found[1].section, "Wiimote1");
    assert_eq!(&text[found[1].value.clone()], b"1");
}

#[test]
fn a_value_loses_its_quotes_only_when_it_has_both() {
    let text = b"a = \"x\"\nb = \"y\nc = z\"\n";
    let found = lines(text);

    assert_eq!(&text[unquoted(text, found[0].value.clone())], b"x");
    assert_eq!(&text[unquoted(text, found[1].value.clone())], b"\"y");
    assert_eq!(&text[unquoted(text, found[2].value.clone())], b"z\"");
}

fn toy(bytes: &[u8]) -> Result<Vec<Occurrence>, String> {
    // Every `id=<text>` line is one id in the place named by its line number.
    let mut at = 0;
    let mut found = Vec::new();
    for (number, line) in bytes.split_inclusive(|&b| b == b'\n').enumerate() {
        if let Some(rest) = line.strip_prefix(b"id=") {
            let text = rest.strip_suffix(b"\n").unwrap_or(rest);
            let start = at + 3;
            found.push(Occurrence {
                place: format!("line {}", number + 1),
                slot: Some(0),
                id: StoredId::Opaque(String::new()),
                written: String::from_utf8_lossy(text).into_owned(),
                spans: std::iter::once(start..start + text.len()).collect(),
                unplugged: false,
            });
        }
        at += line.len();
    }
    Ok(found)
}

fn binding(file: &std::path::Path, place: &str, written: &str) -> StoredBinding {
    StoredBinding {
        unplugged: false,
        file: file.to_owned(),
        place: place.to_owned(),
        slot: Some(0),
        id: StoredId::Opaque(String::new()),
        written: written.to_owned(),
        uses: 1,
    }
}

#[test]
fn staging_a_fix_changes_only_the_bytes_of_its_id() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("pad.cfg");
    let original = b"\xff\xfe not text\r\nid=old\r\nkeep=1\nid=other\n";
    fs::write(&file, original).expect("write");
    let fix = BindingFix {
        binding: binding(&file, "line 2", "old\r"),
        new: "new".to_owned(),
    };

    let staged = stage("demo", &[fix], &toy, &|_, new| Some(new.to_owned())).expect("staged");

    // The id of line 2 reads up to the line break, `\r` included, in this toy format.
    assert_eq!(staged.len(), 1);
    assert_eq!(
        staged[0].bytes,
        b"\xff\xfe not text\r\nid=new\nkeep=1\nid=other\n"
    );
    assert_eq!(staged[0].original, original);
    assert!(staged[0].changed());
}

#[test]
fn a_fix_for_an_id_the_file_no_longer_holds_refuses_and_names_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("pad.cfg");
    fs::write(&file, "id=changed\n").expect("write");
    let fix = BindingFix {
        binding: binding(&file, "line 1", "old"),
        new: "new".to_owned(),
    };

    let err = stage("demo", &[fix], &toy, &|_, new| Some(new.to_owned())).expect_err("refused");

    let text = err.to_string();
    assert!(text.contains(&file.display().to_string()), "{text}");
    assert!(text.contains("changed since it was read"), "{text}");
}

#[test]
fn reading_lists_a_file_that_cannot_be_read_and_goes_on_with_the_others() {
    let dir = tempfile::tempdir().expect("temp dir");
    let good = dir.path().join("good.cfg");
    fs::write(&good, "id=a\nid=a\n").expect("write");
    let bad = dir.path().join("dir.cfg");
    fs::create_dir(&bad).expect("a directory where a file is expected");

    let read = read_all(&[bad.clone(), good.clone()], &toy);

    assert_eq!(read.unreadable.len(), 1);
    assert_eq!(read.unreadable[0].file, bad);
    // Two lines, two places.
    assert_eq!(read.found.len(), 2);
    assert_eq!(read.found[0].file, good);
}

#[test]
fn a_guid_is_written_as_sdl_writes_it_and_read_back() {
    let guid = guid_from_hex("03008FE54c050000cc09000000006800").expect("a GUID");

    assert_eq!(hex(&guid), "03008fe54c050000cc09000000006800");
    assert_eq!(hex(&zero_crc(guid)), "030000004c050000cc09000000006800");
    assert_eq!(guid_from_hex("0300"), None);
    assert_eq!(guid_from_hex("zz008fe54c050000cc09000000006800"), None);
}

fn pads_of(guids: &[&str]) -> Vec<PadFacts> {
    guids
        .iter()
        .map(|guid| PadFacts {
            guid: guid_from_hex(guid).expect("a GUID"),
            name: "pad".to_owned(),
        })
        .collect()
}

const STEAM_VIRTUAL: &str = "03003412de280000ff11000001000000";
const DS4_BLUETOOTH: &str = "050034124c050000cc09000000006800";

#[test]
fn ryubing_writes_the_zeroed_crc_guid_in_dotnet_layout_after_the_index() {
    let pads = pads_of(&[STEAM_VIRTUAL, DS4_BLUETOOTH]);

    // The research's worked examples: a Steam virtual pad and a DualShock 4 over Bluetooth.
    assert_eq!(
        written(ControllerIdForm::RyubingSdl3, &pads, &[0]).as_deref(),
        Some("0-00000003-28de-0000-ff11-000001000000")
    );
    assert_eq!(
        written(ControllerIdForm::RyubingSdl3, &pads, &[1]).as_deref(),
        Some("0-00000005-054c-0000-cc09-000000006800")
    );
}

#[test]
fn ryubing_counts_identical_pads_by_the_zeroed_guid() {
    // The same pad, whose name differs in the CRC only.
    let pads = pads_of(&[
        "03003412de280000ff11000001000000",
        "0300ffffde280000ff11000001000000",
    ]);

    assert_eq!(
        written(ControllerIdForm::RyubingSdl3, &pads, &[1]).as_deref(),
        Some("1-00000003-28de-0000-ff11-000001000000")
    );
}

#[test]
fn ryubing_sdl2_and_sdl3_differ_in_the_third_group_of_a_name_only_guid() {
    let pads = pads_of(&["190034124d795061644e616d65000000"]);

    assert_eq!(
        written(ControllerIdForm::RyubingSdl3, &pads, &[0]).as_deref(),
        Some("0-00000019-794d-5061-644e-616d65000000")
    );
    assert_eq!(
        written(ControllerIdForm::RyubingSdl2, &pads, &[0]).as_deref(),
        Some("0-00000019-794d-6150-644e-616d65000000")
    );
}

#[test]
fn ryubing_writes_a_joy_con_pair_as_the_left_id_and_the_right_id_joined() {
    let pads = pads_of(&[
        "050000007e0500000620000000006800",
        "050000007e0500000720000000006800",
    ]);

    let pair = written(ControllerIdForm::RyubingSdl3, &pads, &[1, 0]);

    // The left Joy-Con first, whichever SDL listed first.
    assert_eq!(
        pair.as_deref(),
        Some("0-00000005-057e-0000-0620-000000006800_0-00000005-057e-0000-0720-000000006800")
    );
}

#[test]
fn eden_zeroes_the_crc_and_counts_the_port_among_the_same_guid() {
    let pads = pads_of(&[STEAM_VIRTUAL, STEAM_VIRTUAL]);

    assert_eq!(
        written(ControllerIdForm::EdenParam, &pads, &[1]).as_deref(),
        Some("guid:03000000de280000ff11000001000000,port:1")
    );
}

#[test]
fn azahar_keeps_the_whole_guid_and_counts_the_port() {
    let pads = pads_of(&[STEAM_VIRTUAL]);

    assert_eq!(
        written(ControllerIdForm::AzaharParam, &pads, &[0]).as_deref(),
        Some("guid:03003412de280000ff11000001000000,port:0")
    );
}

#[test]
fn dolphin_writes_the_sdl_index_among_pads_of_one_name_and_the_name() {
    let mut pads = pads_of(&[STEAM_VIRTUAL, STEAM_VIRTUAL, STEAM_VIRTUAL]);
    pads[0].name = "PS4 Controller".to_owned();
    pads[1].name = "Steam Deck Controller".to_owned();
    pads[2].name = "PS4 Controller".to_owned();

    assert_eq!(
        written(ControllerIdForm::DolphinDevice, &pads, &[2]).as_deref(),
        Some("SDL/1/PS4 Controller")
    );
    assert_eq!(
        written(ControllerIdForm::DolphinDevice, &pads, &[1]).as_deref(),
        Some("SDL/0/Steam Deck Controller")
    );
}

#[test]
fn a_form_that_binds_one_pad_writes_nothing_for_none_or_several() {
    let pads = pads_of(&[STEAM_VIRTUAL, STEAM_VIRTUAL]);

    for form in [
        ControllerIdForm::CemuUuid,
        ControllerIdForm::EdenParam,
        ControllerIdForm::AzaharParam,
        ControllerIdForm::DolphinDevice,
        ControllerIdForm::RyubingSdl3,
    ] {
        assert_eq!(written(form, &pads, &[]), None, "{form:?}");
        assert_eq!(written(form, &pads, &[0, 1]), None, "{form:?}");
        assert_eq!(written(form, &pads, &[7]), None, "{form:?}");
    }
}
