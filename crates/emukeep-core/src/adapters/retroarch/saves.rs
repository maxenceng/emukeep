//! Where RetroArch keeps what it names after the content it loaded: saves, states, and the
//! per-content overrides, options and remaps. A merge changes the content from `Game (Disc 1).chd`
//! in the system's folder to `Game.m3u/Game.m3u`, so each of these moves to the name and folder
//! the new content gives it.
//!
//! RetroArch (`runloop_path_set_redirect`) starts from `savefile_directory`, or the content's
//! folder when that is empty or `savefiles_in_content_dir` is on, adds the name of the content's
//! folder when `sort_savefiles_by_content_enable` is on, then the core's library name when
//! `sort_savefiles_enable` is on; states are the same with the `savestate` settings. Overrides
//! and options are `<config folder>/<library name>/<content name>.cfg` and `.opt`, remaps are in
//! the remaps folder. The names are read from that source, not observed on an install that had
//! disc-named saves.

use std::path::{Path, PathBuf};

use super::folders;
use super::names::Kind;
use super::{RetroArchAdapter, cores, kv};
use crate::adapters::adapter::{AdapterError, read_file};
use crate::adapters::locate;

/// What a folder holds of the content's files.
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

/// A folder RetroArch keeps files named after content in, before and after the content moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentFolder {
    pub kind: ContentKind,
    /// Where the files of the content in the system's folder are.
    pub from: PathBuf,
    /// Where RetroArch will look for those of the content in the set's folder.
    pub to: PathBuf,
}

impl RetroArchAdapter {
    /// The folders of the files RetroArch names after content, for the core `core` (its file
    /// without `.so`) loading content in `old_dir` today and in `new_dir` after a merge. An error
    /// says why they cannot be told: no RetroArch config, a path that is relative, a core with no
    /// info file.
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
            // An empty remaps folder means RetroArch loads none: nothing to move there.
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

    /// Installs whose `retroarch.cfg` is there: RetroArch has run, so it has folders to look in.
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
