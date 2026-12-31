//! Which controllers Dolphin has plugged in: the GameCube ports, `Dolphin.ini [Core] SIDevice<n>`,
//! and each Wii Remote's `Source` in `WiimoteNew.ini`. A layout plugs in every player it writes
//! and unplugs those whose pad is gone. Only an empty port is filled and only what emukeep would
//! fill it with is emptied: a GameCube adapter, a GBA, bongos or a real Wii Remote stay.

use crate::adapters::AdapterError;
use crate::adapters::adapter::{OpenFile, Pins};
use crate::adapters::bindings::{lines, unquoted};
use crate::adapters::player_slot;
use crate::intent::Value;

/// The logical file of the GameCube ports.
const PORTS: &str = "Dolphin.ini";

/// Where one player's controller is plugged in.
pub(super) struct Socket {
    /// The logical file the key is in.
    pub file: &'static str,
    section: String,
    key: String,
    /// What the key holds when a standard controller or an emulated Wii Remote is there.
    plugged: i64,
    /// What the key is taken to hold when it is missing: the first player is plugged in by
    /// Dolphin's own default, the others are not.
    missing: i64,
}

/// What a key holds when nothing is there.
const EMPTY: i64 = 0;

impl Socket {
    /// The GameCube port of the player in `slot`: a standard controller is device 6.
    pub fn port(slot: usize) -> Self {
        Self {
            file: PORTS,
            section: "Core".to_owned(),
            key: format!("SIDevice{slot}"),
            plugged: 6,
            missing: if slot == 0 { 6 } else { EMPTY },
        }
    }

    /// The Wii Remote of the player in `slot`: an emulated one is source 1.
    pub fn remote(slot: usize) -> Self {
        Self {
            file: "WiimoteNew.ini",
            section: format!("Wiimote{}", slot + 1),
            key: "Source".to_owned(),
            plugged: 1,
            missing: if slot == 0 { 1 } else { EMPTY },
        }
    }

    /// The number the key holds, `None` when it holds something else.
    fn holds(&self, file: &OpenFile) -> Result<Option<i64>, AdapterError> {
        let at = player_slot::key_of(file, Some(&self.section), &self.key);
        Ok(match file.codec.get(&at)? {
            None => Some(self.missing),
            Some(Value::Integer(n)) => Some(n),
            Some(Value::String(text)) => text.trim().parse().ok(),
            Some(_) => None,
        })
    }

    /// Whether a native entry says what is plugged in, which a layout leaves as it is.
    pub fn is_pinned(&self, pins: &Pins) -> bool {
        pins.has(self.file, &self.section, &self.key)
    }

    /// Whether nothing is plugged in, as Dolphin reads `file`.
    pub fn is_empty(&self, file: &OpenFile) -> Result<bool, AdapterError> {
        Ok(self.holds(file)? == Some(EMPTY))
    }

    /// Plugs the controller in when nothing is there. Anything else stays.
    pub fn plug(&self, file: &mut OpenFile) -> Result<(), AdapterError> {
        if self.is_empty(file)? {
            player_slot::put(file, &self.section, &self.key, Value::Integer(self.plugged))?;
        }
        Ok(())
    }

    /// Unplugs the controller, when it is the one [`Socket::plug`] puts there. Whether it was.
    pub fn unplug(&self, file: &mut OpenFile) -> Result<bool, AdapterError> {
        if self.holds(file)? != Some(self.plugged) {
            return Ok(false);
        }
        player_slot::put(file, &self.section, &self.key, Value::Integer(EMPTY))?;
        Ok(true)
    }
}

/// Whether the player of `section` of the pad config `file` is set to an SDL pad and nothing
/// else: its device is one and no binding names another device.
pub(super) fn set_to_a_pad(file: &OpenFile, section: &str) -> bool {
    let text = file.codec.render().as_bytes();
    // The last of a repeated key is the one Dolphin keeps.
    let held: std::collections::BTreeMap<String, String> = lines(text)
        .into_iter()
        .filter(|line| line.section.eq_ignore_ascii_case(section))
        .map(|line| {
            let value = String::from_utf8_lossy(&text[unquoted(text, line.value)]).into_owned();
            (line.key.to_ascii_lowercase(), value)
        })
        .collect();
    let Some(device) = held.get("device").filter(|d| d.starts_with("SDL/")) else {
        return false;
    };
    held.values().all(|value| {
        // An input of another device is written in backticks as `<device>:<input>`.
        value
            .split('`')
            .skip(1)
            .step_by(2)
            .filter_map(|input| input.split_once(':'))
            .all(|(named, _)| named == device)
    })
}
