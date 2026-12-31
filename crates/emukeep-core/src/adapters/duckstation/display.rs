//! What a display profile writes in DuckStation: `[GPU] ResolutionScale`, a whole multiple of the
//! PlayStation's 240 lines, and `[Display] AspectRatio`.

use super::{CONFIG, DuckstationAdapter};
use crate::adapters::display::{AspectKey, Console, ProfileEntries};
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::NativeKey;

const BASE_HEIGHT: u32 = 240;

impl DuckstationAdapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        Ok(Console {
            adapter: &self.name,
            install,
            tables: version::duckstation()?,
            base: BASE_HEIGHT,
            resolution: NativeKey::new(CONFIG, Some("GPU"), "ResolutionScale"),
            aspect: Ok(AspectKey {
                key: NativeKey::new(CONFIG, Some("Display"), "AspectRatio"),
                native: "Auto (Game Native)",
                display: "Stretch To Fill",
            }),
        }
        .display(matched))
    }
}
