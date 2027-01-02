use std::path::Path;

use super::version::version;
use crate::import::sfo::Sfo;
use crate::import::swap::{Identity, Updates};

pub(super) const UPDATE_SUFFIX: &str = "-UPDATE";

pub(super) struct Ps4Updates;

impl Updates for Ps4Updates {
    fn is_update_name(&self, _: &Path, name: &str) -> bool {
        name.ends_with(UPDATE_SUFFIX)
    }

    fn title_named(&self, _: &Path, name: &str) -> Option<String> {
        name.strip_suffix(UPDATE_SUFFIX).map(str::to_owned)
    }

    fn read(&self, update: &Path) -> Result<Identity, String> {
        let sfo = Sfo::read(&update.join("sce_sys/param.sfo"))?;
        let title = sfo
            .title_id()
            .ok_or("its param.sfo has no TITLE_ID")?
            .to_owned();
        let app_ver = sfo
            .version()
            .ok_or_else(|| "its param.sfo has no APP_VER".to_owned())
            .and_then(version);
        Ok(Identity {
            title,
            version: app_ver,
        })
    }
}
