use std::path::PathBuf;

use super::folders::Folders;
use super::names::{self, CONFIG, Kind, Logical, Named};
use super::{RetroArchAdapter, cores, game, installs};
use crate::adapters::adapter::{AdapterError, Install, OpenFile, Run, Unsupported, read_file};
use crate::adapters::codec::{self, Format};
use crate::adapters::locate;

pub(super) struct Setup {
    pub location: installs::Location,
    pub folders: Folders,
    pub info: Vec<PathBuf>,
}

impl RetroArchAdapter {
    pub(super) fn location(&self, install: &Install) -> Option<installs::Location> {
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
    }

    pub(super) fn setup(&self, install: &Install) -> Result<Setup, AdapterError> {
        let location = self.location(install).ok_or(Unsupported {
            what: "files of an install that is gone",
        })?;
        let text = read_file(&self.name, CONFIG, &location.cfg)?;
        let folders = location.folders(&text);
        let mut info = folders.info().to_vec();
        info.extend(location.shipped_info());
        Ok(Setup {
            location,
            folders,
            info,
        })
    }

    pub(super) fn refused(&self, file: impl ToString, reason: impl ToString) -> AdapterError {
        AdapterError::FileRefused {
            target: self.name.clone(),
            file: file.to_string(),
            reason: reason.to_string(),
        }
    }

    pub(super) fn path_of(
        &self,
        setup: &Setup,
        named: &Named,
        stem: &str,
    ) -> Result<PathBuf, AdapterError> {
        let label = named.to_string();
        let config = setup
            .folders
            .config()
            .map_err(|why| self.refused(&label, why))?;
        if !cores::known(&named.core, config, &setup.info) {
            return Err(self.refused(
                &label,
                format!(
                    "`{}` is not a core RetroArch knows: it has no folder in {} and no info file \
                     names it; check the spelling",
                    named.core,
                    config.display()
                ),
            ));
        }
        let folder = setup
            .folders
            .of(&named.core, named.kind)
            .map_err(|why| self.refused(&label, why))?;
        Ok(folder.join(named.with_stem(stem)))
    }

    pub(super) fn open_at(
        &self,
        label: &str,
        path: PathBuf,
        seed: Option<PathBuf>,
    ) -> Result<OpenFile, AdapterError> {
        let (original, text) = match read_file(&self.name, label, &path) {
            Ok(text) => (text.clone(), text),
            Err(AdapterError::NotFound { .. }) => {
                let text = match seed {
                    Some(seed) => match read_file(&self.name, label, &seed) {
                        Ok(text) => text,
                        Err(AdapterError::NotFound { .. }) => String::new(),
                        Err(err) => return Err(err),
                    },
                    None => String::new(),
                };
                (String::new(), text)
            }
            Err(err) => return Err(err),
        };
        let codec = codec::open(Format::RetroArchCfg, label, &text)?;
        Ok(OpenFile {
            path,
            original,
            codec,
        })
    }

    pub(super) fn core_file(&self, setup: &Setup, named: &Named) -> Option<PathBuf> {
        if named.kind == Kind::Cfg {
            return None;
        }
        let own = Named {
            folder: None,
            ..named.clone()
        };
        self.path_of(setup, &own, &own.core).ok()
    }

    pub(super) fn one_name_per_file(
        &self,
        setup: &Setup,
        run: &Run<'_>,
    ) -> Result<(), AdapterError> {
        for entry in run.entries {
            let file = &entry.key.file;
            let Ok(Logical::Named(named)) = names::parse(file) else {
                continue;
            };
            let path = self.path_of(setup, &named, named.stem())?;
            let twice = run
                .games
                .iter()
                .find(|(_, files)| files.settings.iter().any(|open| open.path == path));
            if let Some((game, _)) = twice {
                let own = format!("{}.{}", named.core, named.kind.extension());
                return Err(self.refused(
                    file,
                    format!(
                        "it is the same file as `{own}` of game `{game}`, {}: RetroArch tells them \
                         apart by name only, so set the keys of both under one of the two",
                        path.display()
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn game_path(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<(Setup, Named, PathBuf), AdapterError> {
        let named = match names::parse(file) {
            Ok(Logical::Named(named)) if named.folder.is_none() => named,
            _ => {
                return Err(Unsupported {
                    what: "a per-game file other than <Core>.cfg, <Core>.opt or <Core>.rmp",
                }
                .into());
            }
        };
        game::check(game).map_err(|reason| self.refused(file, reason))?;
        let setup = self.setup(install)?;
        let path = self.path_of(&setup, &named, game)?;
        Ok((setup, named, path))
    }
}
