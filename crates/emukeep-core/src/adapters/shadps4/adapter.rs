//! The shadPS4 adapter: native entries in the files its intent declares, and patches by game.

use crate::adapters::version::ShippedTable;
use std::path::{Path, PathBuf};

use super::{Shadps4, Shadps4Install, content};
use crate::adapters::adapter::{
    Adapter, AdapterError, GameFiles, GameSettings, GlobalFiles, IdRules, Install, InstallKind,
    OpenFile, ProbeRecipe, Run, RunState, Unsupported,
};
use crate::adapters::declared::Declared;
use crate::adapters::host::Host;
use crate::adapters::process::{ProcessList, worse};
use crate::adapters::serial::{self, Serial, SerialForm};
use crate::intent::{Content, NativeKey, Target};

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct Shadps4Adapter {
    name: String,
    declared: Declared,
    shadps4: Shadps4,
}

/// Why `id` is not a shadPS4 game id, when it is not.
pub(in crate::adapters) fn game_id_problem(id: &str) -> Option<String> {
    serial::problem(id, "shadPS4", SerialForm::Ps4, "CUSA00207")
}

/// Why `key` cannot be set for one game: shadPS4 has per-game patches only.
pub(in crate::adapters) fn game_key_problem(_: &NativeKey) -> Option<String> {
    Some(
        "shadPS4 has patches per game and nothing else: set this key for all games, or `place` and `enable` patches"
            .to_owned(),
    )
}

impl Shadps4Adapter {
    /// The adapter of `target`, called `name` in the intent.
    pub fn new(name: &str, target: &Target, host: Host) -> Self {
        Self {
            name: name.to_owned(),
            declared: Declared::new(name, target, &host.home),
            shadps4: Shadps4::new(host),
        }
    }

    fn found(&self) -> Option<Shadps4Install> {
        self.shadps4.install().ok()
    }

    /// The folder shadPS4 keeps its patch folders in: the one the intent declares as
    /// `content_dir`, else the install's.
    fn patches(&self) -> Result<PathBuf, AdapterError> {
        match self.declared.content_dir() {
            Some(patches) => Ok(patches),
            None => Ok(self.shadps4.install()?.user_dir.join(content::PATCHES)),
        }
    }
}

impl Adapter for Shadps4Adapter {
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
        let found = self.found();
        if found.is_none() && !self.declared.declares_anything() {
            return Vec::new();
        }
        // A declared start wins, and then the install is the declared one: its kind says what
        // is started, not where the patches were found.
        let (kind, start) = match (self.declared.start(), found) {
            (Some(start), _) => (InstallKind::Declared, Some(start)),
            (None, Some(install)) => (install.kind, Some(install.start())),
            (None, None) => (InstallKind::Declared, None),
        };
        vec![Install {
            kind,
            version: None,
            files: self.declared.files(),
            start,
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

    fn game_settings(&self) -> GameSettings {
        GameSettings::Several
    }

    fn game_id_problem(&self, id: &str) -> Option<String> {
        game_id_problem(id)
    }

    fn stage_content(
        &self,
        _: &Install,
        game: &str,
        files: &mut GameFiles,
        source: &Path,
        item: &Content,
        run: &Run<'_>,
    ) -> Result<(), AdapterError> {
        let serial = Serial::parse(SerialForm::Ps4, game).ok_or(Unsupported {
            what: "a game id other than a serial",
        })?;
        let patches = self.patches()?;
        let game = content::Game {
            target: &self.name,
            serial: &serial,
            patches: &patches,
        };
        content::stage(&game, files, source, item, run)
    }

    fn stage_global_content(
        &self,
        _: &Install,
        files: &mut GlobalFiles,
        source: &Path,
        item: &Content,
    ) -> Result<(), AdapterError> {
        content::stage_global(&self.name, &self.patches()?, files, source, item)
    }

    /// The index of a patch folder is written with the file placed in it.
    fn stages_placed_file(&self, _: &Path) -> bool {
        true
    }

    fn check_run(&self, _: &Install, run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        content::check_run(&self.name, run)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // What the intent declares counts as well: a portable build has a name of its own.
        worse(
            self.shadps4.is_running(processes),
            self.declared.run_state(processes),
        )
    }

    fn can_probe(&self) -> bool {
        false
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let (folder, name) = content::destination_of(&self.name, files, relative)?;
        Ok(self.patches()?.join(folder).join(name))
    }
}
