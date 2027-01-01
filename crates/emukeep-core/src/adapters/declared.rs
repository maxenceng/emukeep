use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::adapter::{AdapterError, Install, OpenFile, RunState, StartCommand, read_file};
use super::codec::{self, Format};
use super::process::{ProcessList, run_state};
use crate::intent::{FileFormat, FirstRunStart, Target};

#[derive(Debug, Clone)]
pub(super) struct Declared {
    name: String,
    target: Target,
    home: PathBuf,
}

impl Declared {
    pub fn new(name: &str, target: &Target, home: &Path) -> Self {
        Self {
            name: name.to_owned(),
            target: target.clone(),
            home: home.to_owned(),
        }
    }

    pub fn expand(&self, path: &str) -> PathBuf {
        match path.strip_prefix('~') {
            Some("") => self.home.clone(),
            Some(rest) if rest.starts_with('/') => self.home.join(rest.trim_start_matches('/')),
            _ => PathBuf::from(path),
        }
    }

    pub fn declares_anything(&self) -> bool {
        !self.target.paths.is_empty()
            || self.target.content_dir.is_some()
            || self.target.start.is_some()
    }

    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        self.target
            .paths
            .iter()
            .map(|(name, file)| (name.clone(), self.expand(&file.path)))
            .collect()
    }

    pub fn start(&self) -> Option<StartCommand> {
        let (program, args) = self.target.start.as_ref()?.split_first()?;
        Some(StartCommand::Program {
            program: self.expand(program),
            args: args.to_vec(),
        })
    }

    pub fn first_run(&self) -> Option<StartCommand> {
        let expanded = |word: &String| self.expand(word).display().to_string();
        match self.target.first_run.as_ref()? {
            FirstRunStart::Command(command) => {
                let (program, args) = command.split_first()?;
                Some(StartCommand::Program {
                    program: self.expand(program),
                    args: args.iter().map(expanded).collect(),
                })
            }
            FirstRunStart::Flatpak(app_id) => Some(StartCommand::Flatpak {
                app_id: app_id.clone(),
                deployment: None,
            }),
        }
    }

    pub fn content_dir(&self) -> Option<PathBuf> {
        self.target
            .content_dir
            .as_deref()
            .map(|dir| self.expand(dir))
    }

    pub fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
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

    pub fn run_state(&self, processes: &dyn ProcessList) -> RunState {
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
}
