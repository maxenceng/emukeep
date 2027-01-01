use crate::adapters::AdapterError;
use crate::adapters::adapter::{OpenFile, Pins};
use crate::adapters::bindings::{lines, unquoted};
use crate::adapters::player_slot;
use crate::intent::Value;

const PORTS: &str = "Dolphin.ini";

pub(super) struct Socket {
    pub file: &'static str,
    section: String,
    key: String,
    plugged: i64,
    missing: i64,
}

const EMPTY: i64 = 0;

impl Socket {
    pub fn port(slot: usize) -> Self {
        Self {
            file: PORTS,
            section: "Core".to_owned(),
            key: format!("SIDevice{slot}"),
            plugged: 6,
            missing: if slot == 0 { 6 } else { EMPTY },
        }
    }

    pub fn remote(slot: usize) -> Self {
        Self {
            file: "WiimoteNew.ini",
            section: format!("Wiimote{}", slot + 1),
            key: "Source".to_owned(),
            plugged: 1,
            missing: if slot == 0 { 1 } else { EMPTY },
        }
    }

    fn holds(&self, file: &OpenFile) -> Result<Option<i64>, AdapterError> {
        let at = player_slot::key_of(file, Some(&self.section), &self.key);
        Ok(match file.codec.get(&at)? {
            None => Some(self.missing),
            Some(Value::Integer(n)) => Some(n),
            Some(Value::String(text)) => text.trim().parse().ok(),
            Some(_) => None,
        })
    }

    pub fn is_pinned(&self, pins: &Pins) -> bool {
        pins.has(self.file, &self.section, &self.key)
    }

    pub fn is_empty(&self, file: &OpenFile) -> Result<bool, AdapterError> {
        Ok(self.holds(file)? == Some(EMPTY))
    }

    pub fn plug(&self, file: &mut OpenFile) -> Result<(), AdapterError> {
        if self.is_empty(file)? {
            player_slot::put(file, &self.section, &self.key, Value::Integer(self.plugged))?;
        }
        Ok(())
    }

    pub fn unplug(&self, file: &mut OpenFile) -> Result<bool, AdapterError> {
        if self.holds(file)? != Some(self.plugged) {
            return Ok(false);
        }
        player_slot::put(file, &self.section, &self.key, Value::Integer(EMPTY))?;
        Ok(true)
    }
}

pub(super) fn set_to_a_pad(file: &OpenFile, section: &str) -> bool {
    let text = file.codec.render().as_bytes();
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
        value
            .split('`')
            .skip(1)
            .step_by(2)
            .filter_map(|input| input.split_once(':'))
            .all(|(named, _)| named == device)
    })
}
