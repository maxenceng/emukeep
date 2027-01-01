use super::{JSON, SH};
use crate::adapters::codec::Codec;
use crate::adapters::version::VersionTables;
use crate::adapters::{AdapterError, Unsupported};
use crate::intent::{NativeKey, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoMapEmulator {
    Dolphin,
    Cemu,
    Ryubing,
}

impl AutoMapEmulator {
    pub const ALL: [Self; 3] = [Self::Dolphin, Self::Cemu, Self::Ryubing];

    pub fn name(self) -> &'static str {
        match self {
            Self::Dolphin => "dolphin",
            Self::Cemu => "cemu",
            Self::Ryubing => "ryubing",
        }
    }

    pub fn json_setting(self) -> String {
        format!("automap.{}", self.json_key())
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|emulator| emulator.name() == name)
    }

    pub fn json_toggle(self) -> NativeKey {
        NativeKey::new(JSON, Some("automap"), self.json_key())
    }

    fn json_key(self) -> &'static str {
        match self {
            Self::Dolphin => "dolphin",
            Self::Cemu => "cemu",
            Self::Ryubing => "yuzu",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMap {
    pub emulator: AutoMapEmulator,
    pub launcher_value: Option<String>,
    pub app_value: String,
    pub on: bool,
    pub on_after_emudeck_applies: bool,
}

impl AutoMap {
    pub fn agrees(&self) -> bool {
        self.on == self.on_after_emudeck_applies
    }
}

pub(super) fn is_on(var: Option<&str>, deck: bool) -> bool {
    match var {
        Some("false") => false,
        None | Some("") => !deck,
        Some(_) => true,
    }
}

pub(super) fn read(
    tables: &VersionTables,
    json: &dyn Codec,
    sh: &dyn Codec,
    deck: bool,
) -> Result<Vec<AutoMap>, AdapterError> {
    AutoMapEmulator::ALL
        .into_iter()
        .map(|emulator| {
            let toggle = NativeKey::new(JSON, Some("automap"), emulator.json_key());
            let var = tables
                .twin(&toggle)
                .filter(|twin| twin.file == SH)
                .ok_or(Unsupported {
                    what: "AutoMap of an emulator whose settings.sh variable is not known",
                })?;
            let launcher_value = sh.get(var)?.map(|value| text(&value));
            let app_value = json
                .get(&toggle)?
                .map_or_else(|| "null".to_owned(), |value| text(&value));
            Ok(AutoMap {
                emulator,
                on: is_on(launcher_value.as_deref(), deck),
                on_after_emudeck_applies: is_on(Some(&app_value), deck),
                launcher_value,
                app_value,
            })
        })
        .collect()
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Integer(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Boolean(b) => b.to_string(),
    }
}

#[cfg(test)]
mod tests;
