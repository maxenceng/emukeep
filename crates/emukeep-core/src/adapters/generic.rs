//! The generic file adapter: native entries in the files a target's `[paths]` declare.
//!
//! It knows each file's path and format and nothing else about the target: no versions, enums,
//! ids, per-game files or probing. A target may also declare the process that tells it runs and
//! the folder it reads content from.

use std::path::{Component, Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, InstallKind, OpenFile, ProbeRecipe, RunState,
    Unsupported, read_file,
};
use super::codec::{self, Format};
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

    fn probe_recipe(&self) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
    }

    fn place_content(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let Some(dir) = &self.target.content_dir else {
            return Err(Unsupported {
                what: "placing content without a content_dir",
            }
            .into());
        };
        // `./` is allowed in a `place` entry; it names the same file without it.
        let relative: PathBuf = relative
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .collect();
        let source = files.join(&relative);
        let stays_under_files = relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !stays_under_files || relative.as_os_str().is_empty() {
            return Err(AdapterError::Io {
                path: source,
                message: "a content file is a path inside files/".to_owned(),
            });
        }
        let destination = self.expand(dir).join(&relative);
        let io_error = |path: &Path, err: std::io::Error| AdapterError::Io {
            path: path.to_owned(),
            message: err.to_string(),
        };
        if !source.is_file() {
            return Err(AdapterError::Io {
                path: source,
                message: "is not a file".to_owned(),
            });
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|err| io_error(parent, err))?;
        }
        std::fs::copy(&source, &destination).map_err(|err| io_error(&destination, err))?;
        Ok(destination)
    }
}
