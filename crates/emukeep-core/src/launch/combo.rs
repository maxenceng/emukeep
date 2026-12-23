//! The quit combo: Share and Options held together for [`HOLD`] on one pad.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How long both buttons are held before the emulator is closed.
pub const HOLD: Duration = Duration::from_millis(600);

/// The two buttons of the combo, which the kernel reports as `BTN_SELECT` (Share, Create, Back)
/// and `BTN_START` (Options, Menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Share,
    Options,
}

/// What the pads hold now, by the name each pad goes by (its evdev node).
#[derive(Debug, Clone, Default)]
pub struct Combo {
    pads: BTreeMap<String, Held>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Held {
    share: bool,
    options: bool,
    /// When the second of the two buttons went down.
    both_since: Option<Instant>,
}

impl Combo {
    pub fn press(&mut self, pad: &str, button: Button, at: Instant) {
        self.set(pad, button, true, at);
    }

    pub fn release(&mut self, pad: &str, button: Button, at: Instant) {
        self.set(pad, button, false, at);
    }

    /// A pad that is gone: what it held no longer counts.
    pub fn forget(&mut self, pad: &str) {
        self.pads.remove(pad);
    }

    /// Whether some pad has held both buttons for [`HOLD`] at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.deadline().is_some_and(|deadline| now >= deadline)
    }

    /// When the earliest pad that holds both buttons will have held them for [`HOLD`]: the time
    /// to look again at, `None` while no pad holds both.
    pub fn deadline(&self) -> Option<Instant> {
        self.pads
            .values()
            .filter_map(|held| held.both_since)
            .min()
            .map(|since| since + HOLD)
    }

    fn set(&mut self, pad: &str, button: Button, down: bool, at: Instant) {
        let held = self.pads.entry(pad.to_owned()).or_default();
        match button {
            Button::Share => held.share = down,
            Button::Options => held.options = down,
        }
        match (held.share && held.options, held.both_since) {
            (true, None) => held.both_since = Some(at),
            (false, Some(_)) => held.both_since = None,
            _ => {}
        }
    }
}
