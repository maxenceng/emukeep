//! What a display profile writes in PCSX2: `[EmuCore/GS] upscale_multiplier` and `AspectRatio`.
//!
//! The multiplier counts from 360 lines, the step PCSX2's own drop-down names its sizes by
//! (`3x Native (~1080px/FHD)`, `4x Native (~1440px/QHD)`, `6x ... (~2160px/4K UHD)`), so the
//! smallest multiplier that reaches a height is the one its drop-down labels with it.

use super::{CONFIG, Pcsx2Adapter};
use crate::adapters::display::{AspectKey, Console, ProfileEntries};
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::NativeKey;

const BASE_HEIGHT: u32 = 360;

impl Pcsx2Adapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        Ok(Console {
            adapter: &self.name,
            install,
            tables: version::pcsx2()?,
            base: BASE_HEIGHT,
            resolution: NativeKey::new(CONFIG, Some("EmuCore/GS"), "upscale_multiplier"),
            aspect: Ok(AspectKey {
                key: NativeKey::new(CONFIG, Some("EmuCore/GS"), "AspectRatio"),
                native: "Auto 4:3/3:2",
                display: "Stretch",
            }),
        }
        .display(matched))
    }
}
