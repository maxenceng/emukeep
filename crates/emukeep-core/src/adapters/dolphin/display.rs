use super::DolphinAdapter;
use crate::adapters::display::{AspectKey, Console, ProfileEntries};
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::NativeKey;

const BASE_HEIGHT: u32 = 480;

const FILE: &str = "GFX.ini";

impl DolphinAdapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        Ok(Console {
            adapter: &self.name,
            install,
            tables: version::dolphin()?,
            base: BASE_HEIGHT,
            resolution: NativeKey::new(FILE, Some("Settings"), "InternalResolution"),
            aspect: Ok(AspectKey {
                key: NativeKey::new(FILE, Some("Settings"), "AspectRatio"),
                native: "auto",
                display: "stretch",
            }),
        }
        .display(matched))
    }
}
