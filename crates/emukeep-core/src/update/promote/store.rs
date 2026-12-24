//! Where `update` keeps its state: `~/.local/state/emukeep`.

use std::fs;
use std::path::{Path, PathBuf};

/// The state folder of `update` and `rollback`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The store at `root`: `$XDG_STATE_HOME/emukeep`, else `~/.local/state/emukeep`.
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `rollback/<emulator>`: the build `emulator` had before its last promotion, and the config
    /// backup taken before it.
    pub fn rollback(&self, emulator: &str) -> PathBuf {
        self.root.join("rollback").join(emulator)
    }

    /// `staging/<emulator>`: what will be the rollback folder once the promotion under way has
    /// been applied. A promotion that fails leaves the rollback folder to the last one that held.
    pub fn staging(&self, emulator: &str) -> PathBuf {
        self.root.join("staging").join(emulator)
    }
}

impl Store {
    /// `installed.toml`.
    pub fn installed(&self) -> PathBuf {
        self.root.join("installed.toml")
    }
}

/// Writes `bytes` to `path` through a temporary file beside it, so a reader sees the old file or
/// the new one.
pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let folder = path
        .parent()
        .ok_or_else(|| format!("{} has no folder", path.display()))?;
    fs::create_dir_all(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    let temp = path.with_extension("part");
    fs::write(&temp, bytes)
        .and_then(|()| fs::rename(&temp, path))
        .map_err(|err| {
            let _ = fs::remove_file(&temp);
            format!("{}: {err}", path.display())
        })
}

impl Store {
    /// `backups`: one folder per run, holding a folder per emulator.
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
}
