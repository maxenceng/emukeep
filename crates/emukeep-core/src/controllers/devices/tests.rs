use std::fs;
use std::path::Path;

use super::*;

/// A keyboard's: letters and no button of a pad.
const KEYBOARD_KEYS: &str = "402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe";
/// A mouse's: `BTN_LEFT` (0x110) and its neighbours, below a pad's buttons.
const MOUSE_KEYS: &str = "70000 0 0 0 0";

fn device(sys: &Path, name: &str, fields: &[(&str, &str)], keys: &str) {
    let dir = sys.join("class/input").join(name);
    fs::create_dir_all(dir.join("id")).expect("create the device");
    fs::create_dir_all(dir.join("capabilities")).expect("create the capabilities");
    fs::write(dir.join("capabilities/key"), format!("{keys}\n")).expect("write the keys");
    for (file, text) in fields {
        let path = if matches!(*file, "bustype" | "vendor" | "product" | "version") {
            dir.join("id").join(file)
        } else {
            dir.join(file)
        };
        fs::write(path, format!("{text}\n")).expect("write a field");
    }
}

fn ds4(sys: &Path, number: u32, uniq: &str) {
    device(
        sys,
        &format!("input{number}"),
        &[
            ("name", "Wireless Controller"),
            ("uniq", uniq),
            ("bustype", "0003"),
            ("vendor", "054c"),
            ("product", "09cc"),
            ("version", "8111"),
        ],
        // `BTN_SOUTH` (0x130): the fifth word from the right, bit 48.
        "1000000000000 0 0 0 0",
    );
}

fn sys() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

#[test]
fn a_pad_is_in_the_fingerprint_with_what_tells_it_apart() {
    let sys = sys();
    ds4(sys.path(), 7, "aa:bb:cc:dd:ee:ff");

    let print = fingerprint(sys.path()).expect("a fingerprint");

    assert!(print.contains("input7"), "{print}");
    assert!(print.contains("054c"), "{print}");
    assert!(print.contains("09cc"), "{print}");
    assert!(print.contains("aa:bb:cc:dd:ee:ff"), "{print}");
    assert!(print.contains("Wireless Controller"), "{print}");
}

#[test]
fn a_keyboard_and_a_mouse_are_not_in_it() {
    let sys = sys();
    ds4(sys.path(), 7, "aa");
    let alone = fingerprint(sys.path()).expect("a fingerprint");
    device(
        sys.path(),
        "input3",
        &[("name", "Keyboard"), ("vendor", "046d")],
        KEYBOARD_KEYS,
    );
    device(
        sys.path(),
        "input4",
        &[("name", "Mouse"), ("vendor", "046d")],
        MOUSE_KEYS,
    );

    assert_eq!(fingerprint(sys.path()), Some(alone));
}

#[test]
fn plugging_a_pad_in_or_out_changes_it() {
    let sys = sys();
    ds4(sys.path(), 7, "aa");
    let one = fingerprint(sys.path());

    ds4(sys.path(), 8, "bb");
    let two = fingerprint(sys.path());
    fs::remove_dir_all(sys.path().join("class/input/input7")).expect("unplug");
    let other = fingerprint(sys.path());

    assert_ne!(one, two);
    assert_ne!(two, other);
    assert_ne!(one, other);
}

#[test]
fn another_serial_in_the_same_slot_changes_it() {
    let sys = sys();
    ds4(sys.path(), 7, "aa");
    let before = fingerprint(sys.path());

    ds4(sys.path(), 7, "bb");

    assert_ne!(before, fingerprint(sys.path()));
}

#[test]
fn a_device_with_a_joydev_node_is_a_pad_whatever_its_buttons() {
    let sys = sys();
    device(sys.path(), "input5", &[("name", "Old stick")], MOUSE_KEYS);
    fs::create_dir_all(sys.path().join("class/input/input5/js0")).expect("create js0");

    assert!(
        fingerprint(sys.path())
            .expect("a fingerprint")
            .contains("Old stick")
    );
}

#[test]
fn a_machine_with_no_pads_has_a_fingerprint_of_nothing() {
    let sys = sys();
    fs::create_dir_all(sys.path().join("class/input")).expect("create the class");

    assert_eq!(fingerprint(sys.path()), Some(String::new()));
}

#[test]
fn a_sysfs_that_cannot_be_read_has_no_fingerprint() {
    let sys = sys();

    assert_eq!(fingerprint(sys.path()), None);
}

#[test]
fn a_device_that_vanishes_half_read_is_left_out_not_a_failure() {
    let sys = sys();
    ds4(sys.path(), 7, "aa");
    fs::create_dir_all(sys.path().join("class/input/input9")).expect("a device with no files");

    assert!(fingerprint(sys.path()).is_some());
}

#[test]
fn a_bit_of_the_key_bitmap_is_found_by_its_code_from_the_right() {
    // 0x130 is the fifth word from the right (0x130 / 64 = 4), bit 48.
    assert!(has_key("1000000000000 0 0 0 0", 0x130));
    assert!(!has_key("1000000000000 0 0 0 0", 0x131));
    assert!(has_key("1 0", 64));
    assert!(!has_key("0 0 0 0 0", 0x130));
    assert!(!has_key("", 0x130));
    assert!(!has_key("zz", 0x130));
}
