//! What a display profile writes in Ryubing: `res_scale` (a whole multiplier from 1 to 4; its
//! `res_scale_custom` is only read when `res_scale` is -1, so it is left as it is), `aspect_ratio`
//! and `docked_mode`.

use super::{CONFIG, RyubingAdapter};
use crate::adapters::display::{self, AspectKey, ProfileEntries, Switch};
use crate::adapters::{AdapterError, Install, version};
use crate::display::Matched;
use crate::intent::{NativeKey, Value};

impl RyubingAdapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        let resolution = NativeKey::new(CONFIG, None, "res_scale");
        let tables = version::ryubing()?;
        Ok(Switch {
            adapter: &self.name,
            install,
            tables,
            max: display::scale_max(&self.name, install, tables, &resolution),
            resolution,
            resolution_value: &|multiplier| Value::Integer(i64::from(multiplier)),
            aspect: AspectKey {
                key: NativeKey::new(CONFIG, None, "aspect_ratio"),
                native: "Fixed16x9",
                display: "Stretched",
            },
            docked: NativeKey::new(CONFIG, None, "docked_mode"),
            docked_value: &|docked| Value::Boolean(docked),
        }
        .display(matched))
    }
}
