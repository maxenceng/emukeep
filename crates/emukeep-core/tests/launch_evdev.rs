//! Reading the joystick evdev nodes: which nodes are pads, the events they send and a pad
//! plugged in after the start. Fixture `sys` and `dev` folders; the nodes are plain files holding
//! `input_event` records.

use std::fs;
use std::path::Path;
use std::time::Duration;

use emukeep_core::launch::{Button, Evdev, PadEvent, Pads};

const BTN_SELECT: u16 = 0x13a;
const BTN_START: u16 = 0x13b;

/// A node `name` with the key bitmap `keys` (words of hex, most significant first).
fn node(sys: &Path, dev: &Path, name: &str, keys: &str, events: &[(u16, u16, i32)]) {
    let caps = sys.join(format!("class/input/{name}/device/capabilities"));
    fs::create_dir_all(&caps).expect("create the capabilities dir");
    fs::write(caps.join("key"), format!("{keys}\n")).expect("write the key bitmap");
    let mut bytes = Vec::new();
    for (kind, code, value) in events {
        bytes.extend_from_slice(&[0u8; 16]);
        bytes.extend_from_slice(&kind.to_le_bytes());
        bytes.extend_from_slice(&code.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    fs::create_dir_all(dev).expect("create the dev dir");
    fs::write(dev.join(name), bytes).expect("write the node");
}

fn drain(evdev: &mut Evdev) -> Vec<PadEvent> {
    let mut seen = Vec::new();
    for _ in 0..20 {
        seen.extend(evdev.next(Duration::from_millis(50)));
        if seen.len() >= 3 {
            break;
        }
    }
    seen
}

#[test]
fn a_pad_with_share_and_options_is_read_and_each_press_is_an_event() {
    let root = tempfile::tempdir().expect("temp dir");
    let (sys, dev) = (root.path().join("sys"), root.path().join("dev"));
    // Bits 314 and 315 are bits 58 and 59 of the fifth word from the end (314 / 64 = 4), which is
    // the first the kernel prints.
    node(
        &sys,
        &dev,
        "event5",
        &format!("{:x} 0 0 0 0", (1u64 << 58) | (1 << 59)),
        &[
            (1, BTN_SELECT, 1),
            (1, BTN_START, 1),
            (0, 0, 0),
            (1, BTN_START, 0),
        ],
    );
    let mut evdev = Evdev::at(&sys, &dev);

    let events = drain(&mut evdev);

    let buttons: Vec<(Button, bool)> = events
        .iter()
        .filter_map(|event| match event {
            PadEvent::Button { button, down, .. } => Some((*button, *down)),
            PadEvent::Gone(_) => None,
        })
        .collect();
    assert_eq!(
        buttons,
        [
            (Button::Share, true),
            (Button::Options, true),
            (Button::Options, false)
        ]
    );
}

#[test]
fn a_node_without_both_buttons_is_not_a_pad_and_is_never_opened() {
    let root = tempfile::tempdir().expect("temp dir");
    let (sys, dev) = (root.path().join("sys"), root.path().join("dev"));
    // A keyboard: no BTN_SELECT or BTN_START. Its node holds a press that must not be read.
    node(
        &sys,
        &dev,
        "event3",
        "ffffffff 0 0 0 0",
        &[(1, BTN_SELECT, 1)],
    );
    // A pad with only one of the two.
    node(
        &sys,
        &dev,
        "event4",
        &format!("{:x} 0 0 0 0", 1u64 << 58),
        &[(1, BTN_SELECT, 1)],
    );
    let mut evdev = Evdev::at(&sys, &dev);

    let events = evdev.next(Duration::from_millis(100));

    assert!(events.is_empty(), "{events:?}");
}

#[test]
fn a_pad_plugged_in_after_the_start_is_picked_up() {
    let root = tempfile::tempdir().expect("temp dir");
    let (sys, dev) = (root.path().join("sys"), root.path().join("dev"));
    fs::create_dir_all(sys.join("class/input")).expect("create sys");
    fs::create_dir_all(&dev).expect("create dev");
    let mut evdev = Evdev::at(&sys, &dev).rescanning_every(Duration::from_millis(20));
    assert!(evdev.next(Duration::from_millis(50)).is_empty());

    node(
        &sys,
        &dev,
        "event9",
        &format!("{:x} 0 0 0 0", (1u64 << 58) | (1 << 59)),
        &[(1, BTN_SELECT, 1), (1, BTN_START, 1)],
    );
    let events = drain(&mut evdev);

    let pressed = events
        .iter()
        .filter(|event| matches!(event, PadEvent::Button { down: true, .. }))
        .count();
    assert_eq!(pressed, 2, "{events:?}");
}

#[test]
fn a_pad_that_goes_away_is_reported_gone_with_the_name_its_events_had() {
    let root = tempfile::tempdir().expect("temp dir");
    let (sys, dev) = (root.path().join("sys"), root.path().join("dev"));
    node(
        &sys,
        &dev,
        "event5",
        &format!("{:x} 0 0 0 0", (1u64 << 58) | (1 << 59)),
        &[(1, BTN_SELECT, 1)],
    );
    let mut evdev = Evdev::at(&sys, &dev);

    let events = drain(&mut evdev);

    let name = |event: &PadEvent| match event {
        PadEvent::Button { pad, .. } | PadEvent::Gone(pad) => pad.clone(),
    };
    let gone: Vec<String> = events
        .iter()
        .filter(|event| matches!(event, PadEvent::Gone(_)))
        .map(name)
        .collect();
    assert_eq!(gone, [name(&events[0])]);
}
