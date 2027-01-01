use super::{AzaharAdapter, CONFIG};
use crate::adapters::display::{Console, ProfileEntries};
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::NativeKey;

const BASE_HEIGHT: u32 = 240;

impl AzaharAdapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        Ok(Console {
            adapter: &self.name,
            install,
            tables: version::azahar()?,
            base: BASE_HEIGHT,
            resolution: NativeKey::new(CONFIG, Some("Renderer"), "resolution_factor"),
            aspect: Err("desktop Azahar never reads `aspect_ratio`: its layout sets the shape"),
        }
        .display(matched))
    }
}
