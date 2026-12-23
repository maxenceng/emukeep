//! The generic file adapter: native entries in the files a target's `[paths]` declare.
//!
//! It knows each file's path and format and nothing else about the target: no versions, enums,
//! ids, per-game files or probing. A target may also declare the process that tells it runs and
//! the folder it reads content from.

use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, InstallKind, OpenFile, ProbeRecipe, RunState,
    StartCommand, Unsupported, read_file,
};
use super::codec::{self, Format};
use super::content;
use super::process::{ProcessList, run_state};
use super::version::VersionTables;
use crate::intent::{FileFormat, Target};

/// The adapter of one generic target.
#[derive(Debug, Clone)]
pub struct GenericFileAdapter {
    name: String,
    target: Target,
    home: PathBuf,
}

impl GenericFileAdapter {
    /// The adapter of `target`, called `name` in the intent. A `~` in its paths is `home`.
    pub fn new(name: &str, target: &Target, home: &Path) -> Self {
        Self {
            name: name.to_owned(),
            target: target.clone(),
            home: home.to_owned(),
        }
    }
}

impl GenericFileAdapter {
    /// `path` with a leading `~` taken as the home dir.
    fn expand(&self, path: &str) -> PathBuf {
        match path.strip_prefix('~') {
            Some("") => self.home.clone(),
            Some(rest) if rest.starts_with('/') => self.home.join(rest.trim_start_matches('/')),
            _ => PathBuf::from(path),
        }
    }
}

impl Adapter for GenericFileAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        None
    }

    fn installs(&self) -> Vec<Install> {
        vec![Install {
            kind: InstallKind::Declared,
            version: None,
            files: self
                .target
                .paths
                .iter()
                .map(|(name, file)| (name.clone(), self.expand(&file.path)))
                .collect(),
            start: self.target.start.as_ref().and_then(|command| {
                let (program, args) = command.split_first()?;
                Some(StartCommand::Program {
                    program: self.expand(program),
                    args: args.to_vec(),
                })
            }),
        }]
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let unknown = || AdapterError::UnknownFile {
            target: self.name.clone(),
            file: file.to_owned(),
        };
        let declared = self.target.paths.get(file).ok_or_else(unknown)?;
        let path = install.files.get(file).ok_or_else(unknown)?;
        let original = read_file(&self.name, file, path)?;
        let format = match declared.format {
            FileFormat::Ini => Format::Ini,
            FileFormat::Yaml => Format::Yaml,
            FileFormat::Json => Format::Json,
            FileFormat::Toml => Format::Toml,
        };
        let codec = codec::open(format, file, &original)?;
        Ok(OpenFile {
            path: path.clone(),
            original,
            codec,
        })
    }

    fn game_file(&self, _: &Install, _: &str, _: &str) -> Result<PathBuf, Unsupported> {
        Err(Unsupported {
            what: "per-game files",
        })
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        let Some(spec) = self
            .target
            .process
            .as_ref()
            .filter(|spec| spec.name.is_some() || spec.flatpak.is_some())
        else {
            return RunState::Undeclared;
        };
        run_state(processes, spec.name.as_deref(), spec.flatpak.as_deref())
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let Some(dir) = &self.target.content_dir else {
            return Err(Unsupported {
                what: "placing content without a content_dir",
            }
            .into());
        };
        let relative = content::inside(files, relative)?;
        Ok(self.expand(dir).join(&relative))
    }
}
