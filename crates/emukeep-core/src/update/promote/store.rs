use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn rollback(&self, emulator: &str) -> PathBuf {
        self.root.join("rollback").join(emulator)
    }

    pub fn staging(&self, emulator: &str) -> PathBuf {
        self.root.join("staging").join(emulator)
    }
}

impl Store {
    pub fn installed(&self) -> PathBuf {
        self.root.join("installed.toml")
    }
}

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
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
}
