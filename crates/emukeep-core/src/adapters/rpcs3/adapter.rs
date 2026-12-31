//! The RPCS3 adapter: native entries in the files its intent declares, and patches by game.

use crate::adapters::version::ShippedTable;
use std::path::{Path, PathBuf};

use super::{Rpcs3, Rpcs3Install, content};
use crate::adapters::adapter::{
    Adapter, AdapterError, GameFiles, GameSettings, GlobalFiles, IdRules, Install, InstallKind,
    OpenFile, ProbeRecipe, Run, RunState, Unsupported,
};
use crate::adapters::declared::Declared;
use crate::adapters::host::Host;
use crate::adapters::process::{ProcessList, worse};
use crate::adapters::serial::{self, Serial, SerialForm};
use crate::intent::{Content, Target};

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct Rpcs3Adapter {
    name: String,
    declared: Declared,
    rpcs3: Rpcs3,
}

/// Why `id` is not an RPCS3 game id, when it is not.
pub(in crate::adapters) fn game_id_problem(id: &str) -> Option<String> {
    serial::problem(id, "RPCS3", SerialForm::Ps3, "BLES00001")
}

/// Why `key` cannot be set for one game: RPCS3 has per-game patches only.
pub(in crate::adapters) fn game_key_problem(_: &crate::intent::NativeKey) -> Option<String> {
    Some(
        "RPCS3 has patches per game and nothing else: set this key for all games, or `place` and `enable` patches"
            .to_owned(),
    )
}

impl Rpcs3Adapter {
    /// The adapter of `target`, called `name` in the intent.
    pub fn new(name: &str, target: &Target, host: Host) -> Self {
        Self {
            name: name.to_owned(),
            declared: Declared::new(name, target, &host.home),
            rpcs3: Rpcs3::new(host),
        }
    }

    fn found(&self) -> Option<Rpcs3Install> {
        self.rpcs3.install().ok()
    }

    /// The folder RPCS3 reads patch files from, and the one it keeps `patch_config.yml` in: the
    /// folder the intent declares as `content_dir` and the one beside it, else the install's.
    fn folders(&self) -> Result<(PathBuf, PathBuf), AdapterError> {
        if let Some(patches) = self.declared.content_dir() {
            let config = patches
                .parent()
                .map(Path::to_owned)
                .ok_or_else(|| AdapterError::Io {
                    path: patches.clone(),
                    message: "is no folder RPCS3 keeps its patches in".to_owned(),
                })?;
            return Ok((patches, config));
        }
        let install = self.rpcs3.install()?;
        Ok((install.config.join(content::PATCHES), install.config))
    }
}

impl Adapter for Rpcs3Adapter {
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
        let serial = Serial::parse(SerialForm::Ps3, game).ok_or(Unsupported {
            what: "a game id other than a serial",
        })?;
        let (patches, config) = self.folders()?;
        let game = content::Game {
            target: &self.name,
            serial: &serial,
            patches: &patches,
            config: &config,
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
        content::stage_global(&self.name, &self.folders()?.0, files, source, item)
    }

    /// A patch file a game's enabling reads is in the run, not on the disk yet.
    fn stages_placed_file(&self, _: &Path) -> bool {
        true
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // What the intent declares counts as well: a portable build has a name of its own.
        worse(
            self.rpcs3.is_running(processes),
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
        let relative = crate::adapters::content::inside(files, relative)?;
        let name = content::file_name(&self.name, &relative)?;
        content::placed_serial(&self.name, &relative, &name)?;
        Ok(self.folders()?.0.join(name))
    }
}
