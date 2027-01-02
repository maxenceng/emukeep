use std::path::Path;

use super::version::parts;
use crate::import::sfo::Sfo;
use crate::import::swap::{Held, Updates, Version};

const UPDATE: &str = "-UPDATE";

pub(super) struct Ps4Updates;

impl Updates for Ps4Updates {
    fn holds(&self, _: &Path, name: &str) -> bool {
        name.ends_with(UPDATE)
    }

    fn title_named(&self, _: &Path, name: &str) -> Option<String> {
        name.strip_suffix(UPDATE).map(str::to_owned)
    }

    fn read(&self, update: &Path) -> Result<Held, String> {
        let sfo = Sfo::read(&update.join("sce_sys/param.sfo"))?;
        let title = sfo
            .title_id()
            .ok_or("its param.sfo has no TITLE_ID")?
            .to_owned();
        let version = sfo
            .version()
            .ok_or_else(|| "its param.sfo has no APP_VER".to_owned())
            .and_then(|label| Ok(Version::new(parts(label)?, label)));
        Ok(Held { title, version })
    }
}
