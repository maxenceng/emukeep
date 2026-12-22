//! What an adapter reads of the machine it runs on, handed in so no test reads the real one.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Where the firmware says the machine's product name is.
const DMI_PRODUCT_NAME: &str = "/sys/devices/virtual/dmi/id/product_name";

/// What a Steam Deck's firmware calls itself: the LCD model and the OLED one.
const DECK_PRODUCTS: [&str; 2] = ["Jupiter", "Galileo"];

/// Where the user's home is, which variables are set, what is on `PATH` and where the system's
/// Flatpak installation is. [`Host::at`] is a machine with nothing set and no system installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub home: PathBuf,
    /// The environment variables that are set, whichever an adapter reads. A variable whose name
    /// is not UTF-8 is left out: no adapter reads one.
    pub env: BTreeMap<String, OsString>,
    /// The directories of `PATH`, in order.
    pub path: Vec<PathBuf>,
    /// The system installation of Flatpak, when there is one to look in.
    pub flatpak_system: Option<PathBuf>,
    /// The machine's DMI product name (`Jupiter` for a Steam Deck LCD, `Galileo` for an OLED), when
    /// it has one. EmuDeck's launchers read it to tell a Deck from any other machine.
    pub product_name: Option<String>,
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
            product_name: None,
        }
    }

    /// The machine whose environment is `vars` (`std::env::vars_os()` for the real one), with
    /// Flatpak's usual system installation and the product name its firmware reports.
    pub fn from_env(home: &Path, vars: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        let env: BTreeMap<String, OsString> = vars
            .into_iter()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
            .collect();
        Self {
            path: env
                .get("PATH")
                .map(|path| std::env::split_paths(path).collect())
                .unwrap_or_default(),
            env,
            flatpak_system: Some(PathBuf::from("/var/lib/flatpak")),
            product_name: std::fs::read_to_string(DMI_PRODUCT_NAME)
                .ok()
                .map(|name| name.trim().to_owned()),
            ..Self::at(home)
        }
    }

    /// Whether this is a Steam Deck: its firmware calls it `Jupiter` (LCD) or `Galileo` (OLED).
    pub fn is_steam_deck(&self) -> bool {
        self.product_name
            .as_deref()
            .is_some_and(|product| DECK_PRODUCTS.contains(&product))
    }

    /// The first of `names` that a directory of `PATH` holds as a file, looked for directory by
    /// directory in `PATH`'s order.
    pub(super) fn find_binary(&self, names: &[&str]) -> Option<PathBuf> {
        self.path
            .iter()
            .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
            .find(|binary| binary.is_file())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variable_is_kept_and_path_is_split_in_order() {
        let vars = [
            ("DOLPHIN_EMU_USERPATH", "/u"),
            ("SOME_EMULATOR_HOME", "/e"),
            ("PATH", "/a:/b"),
        ]
        .map(|(name, value)| (OsString::from(name), OsString::from(value)));

        let host = Host::from_env(Path::new("/home/user"), vars);

        assert_eq!(
            host.path_env("SOME_EMULATOR_HOME"),
            Some(PathBuf::from("/e"))
        );
        assert_eq!(
            host.path_env("DOLPHIN_EMU_USERPATH"),
            Some(PathBuf::from("/u"))
        );
        assert_eq!(host.path, [PathBuf::from("/a"), PathBuf::from("/b")]);
    }
}
