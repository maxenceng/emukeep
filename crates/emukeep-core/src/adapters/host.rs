use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const DMI: &str = "devices/virtual/dmi/id";

const DECK_PRODUCTS: [&str; 2] = ["Jupiter", "Galileo"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub home: PathBuf,
    pub env: BTreeMap<String, OsString>,
    pub path: Vec<PathBuf>,
    pub flatpak_system: Option<PathBuf>,
    pub product_name: Option<String>,
    pub board_vendor: Option<String>,
}

impl Host {
    pub fn at(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
            env: BTreeMap::new(),
            path: Vec::new(),
            flatpak_system: None,
            product_name: None,
            board_vendor: None,
        }
    }

    pub fn from_env(
        home: &Path,
        vars: impl IntoIterator<Item = (OsString, OsString)>,
        sysfs: &Path,
    ) -> Self {
        let firmware = |name: &str| {
            std::fs::read_to_string(sysfs.join(DMI).join(name))
                .ok()
                .map(|text| text.trim().to_owned())
        };
        let env: BTreeMap<String, OsString> = vars
            .into_iter()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
            .collect();
        let flatpak_system = env
            .get("FLATPAK_SYSTEM_DIR")
            .filter(|dir| !dir.is_empty())
            .map_or_else(|| PathBuf::from("/var/lib/flatpak"), PathBuf::from);
        Self {
            path: env
                .get("PATH")
                .map(|path| std::env::split_paths(path).collect())
                .unwrap_or_default(),
            env,
            flatpak_system: Some(flatpak_system),
            product_name: firmware("product_name"),
            board_vendor: firmware("board_vendor"),
            ..Self::at(home)
        }
    }

    pub fn is_steam_deck(&self) -> bool {
        self.board_vendor.as_deref() == Some("Valve")
            && self
                .product_name
                .as_deref()
                .is_some_and(|product| DECK_PRODUCTS.contains(&product))
    }

    pub(super) fn find_binary(&self, names: &[&str]) -> Option<PathBuf> {
        self.path
            .iter()
            .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
            .find(|binary| binary.is_file())
    }

    pub fn absolute_env(&self, name: &str) -> Option<PathBuf> {
        let path = PathBuf::from(self.env.get(name)?);
        path.is_absolute().then_some(path)
    }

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

        let host = Host::from_env(Path::new("/home/user"), vars, Path::new("/nonexistent"));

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

    #[test]
    fn the_system_flatpak_is_where_flatpak_says_or_var_lib_flatpak() {
        let host = |vars: &[(&str, &str)]| {
            Host::from_env(
                Path::new("/home/user"),
                vars.iter()
                    .map(|(name, value)| (OsString::from(name), OsString::from(value))),
                Path::new("/nonexistent"),
            )
        };

        assert_eq!(
            host(&[("FLATPAK_SYSTEM_DIR", "/elsewhere")]).flatpak_system,
            Some(PathBuf::from("/elsewhere"))
        );
        for vars in [&[][..], &[("FLATPAK_SYSTEM_DIR", "")][..]] {
            assert_eq!(
                host(vars).flatpak_system,
                Some(PathBuf::from("/var/lib/flatpak"))
            );
        }
    }

    #[test]
    fn the_deck_is_told_by_the_firmware_vendor_and_product_under_the_sysfs_given() {
        for (vendor, product, deck) in [
            ("Valve", "Jupiter", true),
            ("Valve", "Galileo", true),
            ("Valve", "Index", false),
            ("Other", "Jupiter", false),
        ] {
            let sys = tempfile::tempdir().expect("temp dir");
            let dmi = sys.path().join(DMI);
            std::fs::create_dir_all(&dmi).expect("dmi dir");
            std::fs::write(dmi.join("board_vendor"), format!("{vendor}\n")).expect("vendor");
            std::fs::write(dmi.join("product_name"), format!("{product}\n")).expect("product");

            let host = Host::from_env(Path::new("/home/user"), [], sys.path());

            assert_eq!(host.is_steam_deck(), deck, "{vendor} {product}");
        }
        let bare = tempfile::tempdir().expect("temp dir");
        assert!(!Host::from_env(Path::new("/home/user"), [], bare.path()).is_steam_deck());
    }
}
