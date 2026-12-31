//! What a display profile writes in Azahar: `[Renderer] resolution_factor`, a whole multiple of
//! the 3DS's 240 lines (the top screen's height, which is what its factor counts: `5x Native` is
//! 2000x1200). It has no aspect key: `aspect_ratio` is read by the Android app only, so the
//! desktop's layout sets the shape and a profile's aspect has nothing to write.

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
