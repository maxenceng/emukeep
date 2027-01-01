use std::path::{Path, PathBuf};

use super::folders;
use super::names::Kind;
use super::{RetroArchAdapter, cores, kv};
use crate::adapters::adapter::{AdapterError, read_file};
use crate::adapters::locate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    Saves,
    States,
    Overrides,
    Remaps,
}

impl ContentKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Saves => "saves",
            Self::States => "states",
            Self::Overrides => "overrides",
            Self::Remaps => "remaps",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentFolder {
    pub kind: ContentKind,
    pub from: PathBuf,
    pub to: PathBuf,
}

impl RetroArchAdapter {
    pub fn content_folders(
        &self,
        core: &str,
        old_dir: &Path,
        new_dir: &Path,
    ) -> Result<Vec<ContentFolder>, AdapterError> {
        let install = self
            .installs_with_config()
            .into_iter()
            .next()
            .ok_or_else(|| AdapterError::NoInstall {
                target: self.name.clone(),
            })?;
        let setup = self.setup(&install)?;
        let cfg = read_file(&self.name, "retroarch.cfg", &setup.location.cfg)?;
        let held = kv::pairs(&cfg);
        let library = cores::library_name(core, &setup.info).ok_or_else(|| {
            self.refused(
                "retroarch.cfg",
                format!("no info file names the core `{core}`, so its folder name is not known"),
            )
        })?;
        let home = &setup.location.home;
        let flag = |name: &str| kv::flag(&cfg, name).unwrap_or(false);
        let mut found = Vec::new();
        for (kind, dir_key, in_content, by_content, by_core) in [
            (
                ContentKind::Saves,
                "savefile_directory",
                "savefiles_in_content_dir",
                "sort_savefiles_by_content_enable",
                "sort_savefiles_enable",
            ),
            (
                ContentKind::States,
                "savestate_directory",
                "savestates_in_content_dir",
                "sort_savestates_by_content_enable",
                "sort_savestates_enable",
            ),
        ] {
            let base = match held.get(dir_key).filter(|value| !value.is_empty()) {
                Some(value) if !flag(in_content) => Some(
                    folders::resolve(dir_key, value, home)
                        .path()
                        .map(Path::to_owned)
                        .map_err(|why| self.refused("retroarch.cfg", why))?,
                ),
                _ => None,
            };
            let place = |content: &Path| {
                let mut dir = base.clone().unwrap_or_else(|| content.to_owned());
                if flag(by_content)
                    && let Some(name) = content.file_name()
                {
                    dir = dir.join(name);
                }
                if flag(by_core) {
                    dir = dir.join(&library);
                }
                dir
            };
            found.push(ContentFolder {
                kind,
                from: place(old_dir),
                to: place(new_dir),
            });
        }
        for (kind, file) in [
            (ContentKind::Overrides, Kind::Cfg),
            (ContentKind::Remaps, Kind::Rmp),
        ] {
            if let Ok(dir) = setup.folders.of(&library, file) {
                found.push(ContentFolder {
                    kind,
                    from: dir.clone(),
                    to: dir,
                });
            }
        }
        Ok(found)
    }

    fn installs_with_config(&self) -> Vec<crate::adapters::Install> {
        use crate::adapters::Adapter;
        self.installs()
            .into_iter()
            .filter(|install| {
                locate::find(
                    super::installs::locations(&self.host),
                    install,
                    self.runtime.as_ref(),
                )
                .is_some_and(|location| location.cfg.is_file())
            })
            .collect()
    }
}
