//! The generic file adapter: native entries in the files a target's `[paths]` declare.
//!
//! It knows each file's path and format and nothing else about the target: no versions, enums,
//! ids, per-game files or probing. A target may also declare the process that tells it runs
//! and the folder it reads content from.

use crate::adapters::version::ShippedTable;
use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, CloseMethod, IdRules, Install, InstallKind, OpenFile, ProbeRecipe,
    RunState, StartCommand, StartMode, Unsupported, WriteMoment,
};
use super::content;
use super::declared::Declared;
use super::process::ProcessList;
use crate::intent::Target;

/// The adapter of one generic target.
#[derive(Debug, Clone)]
pub struct GenericFileAdapter {
    name: String,
    declared: Declared,
}

impl GenericFileAdapter {
    /// The adapter of `target`, called `name` in the intent. A `~` in its paths is `home`.
    pub fn new(name: &str, target: &Target, home: &Path) -> Self {
        Self {
            name: name.to_owned(),
            declared: Declared::new(name, target, home),
        }
    }
}

impl Adapter for GenericFileAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        None
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        None
    }

    fn installs(&self) -> Vec<Install> {
        vec![Install {
            kind: InstallKind::Declared,
            version: None,
            files: self.declared.files(),
            start: self.declared.start(),
        }]
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        self.declared.open(install, file)
    }

    fn game_file(&self, _: &Install, _: &str, _: &str) -> Result<PathBuf, Unsupported> {
        Err(Unsupported {
            what: "per-game files",
        })
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        self.declared.run_state(processes)
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn first_run_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        if self.declared.first_run().is_none() {
            return Err(Unsupported {
                what: "starting a generic target that declares no [first_run]",
            });
        }
        // Nothing is known of it but how to start it, so it is closed as its window is and seeded
        // with nothing. Whether it writes at its start or only as it closes (PPSSPP) is not known
        // either: it is closed once every file the intent writes is there, or when none came.
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::WmDeleteWindow,
            Vec::new(),
        )
        .writing(WriteMoment::MaybeAtStart))
    }

    fn first_run_command(&self, _: &Install) -> Option<StartCommand> {
        self.declared.first_run()
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let Some(dir) = self.declared.content_dir() else {
            return Err(Unsupported {
                what: "placing content without a content_dir",
            }
            .into());
        };
        let relative = content::inside(files, relative)?;
        Ok(dir.join(&relative))
    }
}
