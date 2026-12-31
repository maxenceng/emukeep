//! What a display profile writes in Dolphin: `GFX.ini [Settings] InternalResolution`, a whole
//! multiple of the game's 480 lines (the GameCube's and the Wii's video height), and
//! `AspectRatio`: `auto` for the native aspect, `stretch` to fill the output.

use super::DolphinAdapter;
use crate::adapters::display::{AspectKey, Console, ProfileEntries};
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::NativeKey;

/// The height of what the GameCube and the Wii draw: the multiplier counts from it.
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
