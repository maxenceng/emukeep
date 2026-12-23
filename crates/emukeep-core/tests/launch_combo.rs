//! The quit combo: Share and Options held together for 0.6 s on one pad.

use std::time::{Duration, Instant};

use emukeep_core::launch::{Button, Combo, HOLD};

fn ms(base: Instant, millis: u64) -> Instant {
    base + Duration::from_millis(millis)
}

#[test]
fn the_hold_is_six_tenths_of_a_second() {
    assert_eq!(HOLD, Duration::from_millis(600));
}

#[test]
fn both_buttons_held_for_exactly_the_hold_fire() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("pad", Button::Share, ms(t, 0));
    combo.press("pad", Button::Options, ms(t, 100));

    assert!(
        !combo.due(ms(t, 699)),
        "just under the hold, counted from the second press"
    );
    assert!(combo.due(ms(t, 700)), "exactly the hold");
}

#[test]
fn a_press_shorter_than_the_hold_does_nothing() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("pad", Button::Share, ms(t, 0));
    combo.press("pad", Button::Options, ms(t, 0));
    combo.release("pad", Button::Options, ms(t, 599));

    assert!(!combo.due(ms(t, 600)));
    assert!(
        !combo.due(ms(t, 5_000)),
        "a released combo never fires later"
    );
    assert_eq!(combo.deadline(), None);
}

#[test]
fn one_button_held_for_ever_does_nothing() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("pad", Button::Share, ms(t, 0));

    assert!(!combo.due(ms(t, 60_000)));
    assert_eq!(combo.deadline(), None);
}

#[test]
fn a_released_and_pressed_again_combo_counts_from_the_new_press() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("pad", Button::Share, ms(t, 0));
    combo.press("pad", Button::Options, ms(t, 0));
    combo.release("pad", Button::Share, ms(t, 500));
    combo.press("pad", Button::Share, ms(t, 550));

    assert!(!combo.due(ms(t, 1_100)));
    assert!(combo.due(ms(t, 1_150)));
}

#[test]
fn the_two_buttons_on_two_different_pads_do_not_make_a_combo() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("one", Button::Share, ms(t, 0));
    combo.press("two", Button::Options, ms(t, 0));

    assert!(!combo.due(ms(t, 10_000)));
}

#[test]
fn a_pad_that_goes_away_holding_the_combo_ends_it() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("pad", Button::Share, ms(t, 0));
    combo.press("pad", Button::Options, ms(t, 0));
    combo.forget("pad");

    assert!(!combo.due(ms(t, 10_000)));
}

#[test]
fn a_deadline_tells_when_to_look_again() {
    let t = Instant::now();
    let mut combo = Combo::default();
    combo.press("pad", Button::Share, ms(t, 0));
    combo.press("pad", Button::Options, ms(t, 40));

    assert_eq!(combo.deadline(), Some(ms(t, 640)));
}
