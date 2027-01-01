use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const HOLD: Duration = Duration::from_millis(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Share,
    Options,
}

#[derive(Debug, Clone, Default)]
pub struct Combo {
    pads: BTreeMap<String, Held>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Held {
    share: bool,
    options: bool,
    both_since: Option<Instant>,
}

impl Combo {
    pub fn press(&mut self, pad: &str, button: Button, at: Instant) {
        self.set(pad, button, true, at);
    }

    pub fn release(&mut self, pad: &str, button: Button, at: Instant) {
        self.set(pad, button, false, at);
    }

    pub fn forget(&mut self, pad: &str) {
        self.pads.remove(pad);
    }

    pub fn due(&self, now: Instant) -> bool {
        self.deadline().is_some_and(|deadline| now >= deadline)
    }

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
