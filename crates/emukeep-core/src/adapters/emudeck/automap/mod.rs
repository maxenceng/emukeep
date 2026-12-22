//! EmuDeck's AutoMap: the launch-time rewrite of an emulator's pad bindings, and whether it is on.

use super::{JSON, SH};
use crate::adapters::codec::Codec;
use crate::adapters::version::VersionTables;
use crate::adapters::{AdapterError, Unsupported};
use crate::intent::{NativeKey, Value};

/// An emulator whose bindings AutoMap rewrites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoMapEmulator {
    Dolphin,
    Cemu,
    Ryubing,
}

impl AutoMapEmulator {
    pub const ALL: [Self; 3] = [Self::Dolphin, Self::Cemu, Self::Ryubing];

    /// The name the intent and the report give the emulator.
    pub fn name(self) -> &'static str {
        match self {
            Self::Dolphin => "dolphin",
            Self::Cemu => "cemu",
            Self::Ryubing => "ryubing",
        }
    }

    /// The setting in EmuDeck's `settings.json` that turns AutoMap off for the emulator, as the
    /// person who opens the file reads it: `automap.yuzu` for Ryubing.
    pub fn json_setting(self) -> String {
        format!("automap.{}", self.json_key())
    }

    /// The emulator the intent and the report call `name`, when AutoMap rewrites its bindings.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|emulator| emulator.name() == name)
    }

    /// The key of `settings.json` that holds the toggle, as an entry of the intent names it: an
    /// entry setting it to false turns AutoMap off for the emulator.
    pub fn json_toggle(self) -> NativeKey {
        NativeKey::new(JSON, Some("automap"), self.json_key())
    }

    /// The key under `automap` in `settings.json`. The app calls the Switch toggle `yuzu`.
    fn json_key(self) -> &'static str {
        match self {
            Self::Dolphin => "dolphin",
            Self::Cemu => "cemu",
            Self::Ryubing => "yuzu",
        }
    }
}

/// Whether AutoMap is on for one emulator, by what each of EmuDeck's two files says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMap {
    pub emulator: AutoMapEmulator,
    /// What `settings.sh` holds for the emulator, as the launchers read it; `None` when it is not
    /// set.
    pub launcher_value: Option<String>,
    /// What `settings.json` holds, as the app writes it into `settings.sh` the next time it
    /// applies its settings: `null` for a toggle that is null or absent.
    pub app_value: String,
    /// Whether the launcher rewrites the emulator's bindings now.
    pub on: bool,
    /// Whether it would after the app applies its settings again.
    pub on_after_emudeck_applies: bool,
}

impl AutoMap {
    /// Whether the two files give the same state, so that the app applying its settings changes
    /// nothing.
    pub fn agrees(&self) -> bool {
        self.on == self.on_after_emudeck_applies
    }
}

/// Whether EmuDeck's launcher rewrites the bindings, given what `settings.sh` holds for the
/// emulator's variable: `None` when it is not set. `deck` is whether the machine is a Steam Deck.
///
/// The launchers (`emuDeckDolphin.sh`, `emuDeckCemu.sh`, `emuDeckRyujinx.sh`) skip the rewrite
/// for exactly the text `false`, and on a Deck also for an empty or unset variable.
pub(super) fn is_on(var: Option<&str>, deck: bool) -> bool {
    match var {
        Some("false") => false,
        None | Some("") => !deck,
        Some(_) => true,
    }
}

/// The AutoMap state of each emulator, from the two files as opened.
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
            // `jq` writes a null or absent toggle as the word `null`.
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

/// A value as a shell sees it once `jq` has written it into `settings.sh`.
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
