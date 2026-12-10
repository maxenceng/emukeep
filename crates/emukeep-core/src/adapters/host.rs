//! What an adapter reads of the machine it runs on, handed in so no test reads the real one.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The environment variables an adapter may read.
const READ: [&str; 3] = ["DOLPHIN_EMU_USERPATH", "XDG_CONFIG_HOME", "XDG_DATA_HOME"];

/// Where the user's home is, which variables are set, what is on `PATH` and where the system's
/// Flatpak installation is. [`Host::at`] is a machine with nothing set and no system installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub home: PathBuf,
    /// The variables of [`READ`] that are set.
    pub env: BTreeMap<String, OsString>,
    /// The directories of `PATH`, in order.
    pub path: Vec<PathBuf>,
    /// The system installation of Flatpak, when there is one to look in.
    pub flatpak_system: Option<PathBuf>,
}

impl Host {
    /// A machine whose home is `home` and which has no variable set, nothing on `PATH` and no
    /// system Flatpak: what a test starts from.
    pub fn at(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
            env: BTreeMap::new(),
            path: Vec::new(),
            flatpak_system: None,
        }
    }

    /// The machine `env` describes, with Flatpak's usual system installation.
    pub fn from_env(home: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> Self {
        Self {
            env: READ
                .iter()
                .filter_map(|name| Some(((*name).to_owned(), env(name)?)))
                .collect(),
            path: env("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
            flatpak_system: Some(PathBuf::from("/var/lib/flatpak")),
            ..Self::at(home)
        }
    }

    /// `name` as a path, when it is set and absolute: the XDG rule, which ignores a relative one.
    pub fn absolute_env(&self, name: &str) -> Option<PathBuf> {
        let path = PathBuf::from(self.env.get(name)?);
        path.is_absolute().then_some(path)
    }

    /// `name` as a path, whatever it holds, when it is set and not empty.
    pub fn path_env(&self, name: &str) -> Option<PathBuf> {
        self.env
            .get(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    }
}
