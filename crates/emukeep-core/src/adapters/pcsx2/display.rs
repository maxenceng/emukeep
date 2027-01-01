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
