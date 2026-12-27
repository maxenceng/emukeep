//! The first run a target that was never run needs, as `apply` would make it, and why it could
//! not be made.

use std::path::Path;

use crate::adapters::{Adapter, Install, StartMode};
use crate::apply;
use crate::display::Matched;
use crate::intent::Intent;

/// The first runs a target needs before it can be written, and why they cannot be made.
pub(super) struct FirstRun {
    pub pending: Vec<apply::Pending>,
    pub cause: Option<String>,
    /// The cause, when it is gamescope.
    pub without_gamescope: Option<String>,
    /// Whether only a layout asks for them that `apply` skips when no pad is connected, so that
    /// it may need none.
    pub only_with_a_pad: bool,
}

impl FirstRun {
    pub fn of(
        name: &str,
        adapter: &dyn Adapter,
        installs: &[Install],
        intent: &Intent,
        display: Option<&Matched>,
        gamescope: &dyn Fn() -> Result<(), String>,
    ) -> Self {
        // The pads are not asked about: a layout the intent asks for counts as written.
        let pending = apply::needed(adapter, intent, name, installs, display, &|_| {
            apply::wants_layout(adapter, intent)
        });
        let only_with_a_pad = !pending.is_empty()
            && adapter.layout_needs_pad_id()
            && apply::needed(adapter, intent, name, installs, display, &|_| false).is_empty();
        let mut cause = None;
        let mut without_gamescope = None;
        for one in &pending {
            match apply::how(adapter, &one.install) {
                Err(why) => cause = Some(why),
                Ok((_, recipe)) if recipe.start == StartMode::NestedDisplay => {
                    if let Err(why) = gamescope() {
                        cause = Some(why.clone());
                        without_gamescope = Some(why);
                    }
                }
                Ok(_) => {}
            }
        }
        Self {
            pending,
            cause,
            without_gamescope,
            only_with_a_pad,
        }
    }

    /// Whether a first run makes the missing `file` of `install`, at `path`.
    pub fn makes(&self, adapter: &dyn Adapter, install: &Install, path: &Path) -> bool {
        self.pending.iter().any(|one| {
            let written = one.paths();
            match adapter.main_config() {
                // The run that writes an install's main config writes the rest of it.
                Some(main) => adapter
                    .file_path(install, main)
                    .is_ok_and(|main| written.contains(&main)),
                None => written.iter().any(|held| held == path),
            }
        })
    }
}
