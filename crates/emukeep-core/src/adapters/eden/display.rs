//! What a display profile writes in Eden: `[Renderer] resolution_setup` as the name of a whole
//! multiplier (`2x`, which the version tables turn into the index the install reads), `aspect_ratio`
//! and `[System] use_docked_mode`.
//!
//! The largest multiplier is the largest whole one the install's enum has a name for, so the
//! cap follows the same table the name is translated by.

use super::{CONFIG, EdenAdapter};
use crate::adapters::display::{AspectKey, ProfileEntries, Switch};
use crate::adapters::version::Lookup;
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::{NativeKey, Value};

impl EdenAdapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        let resolution = NativeKey::new(CONFIG, Some("Renderer"), "resolution_setup");
        let tables = version::eden()?;
        Ok(Switch {
            adapter: &self.name,
            install,
            tables,
            max: largest(&self.name, install, &resolution),
            resolution,
            resolution_value: &|multiplier| Value::String(format!("{multiplier}x")),
            aspect: AspectKey {
                key: NativeKey::new(CONFIG, Some("Renderer"), "aspect_ratio"),
                native: "16_9",
                display: "stretch",
            },
            docked: NativeKey::new(CONFIG, Some("System"), "use_docked_mode"),
            docked_value: &|docked| Value::Integer(i64::from(docked)),
        }
        .display(matched))
    }
}

/// The largest whole multiplier the install's `resolution_setup` enum names (`8x`), or why that
/// is not known.
fn largest(adapter: &str, install: &Install, key: &NativeKey) -> Result<u32, String> {
    let nothing = |why: String| format!("{adapter}: the render target is not written: {why}");
    let tables = version::eden().map_err(|err| nothing(err.to_string()))?;
    let Some(at) = &install.version else {
        return Err(nothing(
            "its version could not be read, so the resolutions it names are not known".to_owned(),
        ));
    };
    match tables.enum_table(key, at) {
        Lookup::Found(table) => table
            .values
            .keys()
            .filter_map(|name| name.strip_suffix('x')?.parse::<u32>().ok())
            .max()
            .ok_or_else(|| nothing("its version names no whole multiplier".to_owned())),
        Lookup::Unknown | Lookup::NotTabled => Err(nothing(format!(
            "version {} is not one whose resolutions were read",
            tables.scheme().format(at)
        ))),
    }
}
