//! What `import` needs of Cemu to place Wii U downloads: its MLC folder, where decrypted titles
//! are installed, and its game paths, where a NUS dump is kept. Both are in `settings.xml`
//! (`<mlc_path>` and `<GamePaths><Entry>`); an empty `<mlc_path>` is `mlc01` of Cemu's data
//! folder.

use std::fs;
use std::path::PathBuf;

use super::{CemuAdapter, installs};
use crate::adapters::AdapterError;
use crate::adapters::codec::XmlDocument;
use crate::intent::NativeKey;

/// Cemu's folders for Wii U titles, for the install the adapter finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiiuStorage {
    /// The MLC: decrypted titles live in `usr/title/<hi>/<lo>` of it.
    pub mlc: PathBuf,
    /// The game paths of `settings.xml`, in order. Empty when it lists none, or Cemu has not
    /// been run.
    pub game_paths: Vec<PathBuf>,
    /// The `settings.xml` they were read from, which may not be there.
    pub settings: PathBuf,
}

impl CemuAdapter {
    /// Cemu's MLC and game paths. With several installs, the first that has a `settings.xml` is
    /// the one (the first at all when none has): the order is the adapter's, AppImage, Flatpak,
    /// then native. Nothing is written.
    pub fn wiiu_storage(&self) -> Result<WiiuStorage, AdapterError> {
        let locations = installs::locations(&self.host);
        let location = locations
            .iter()
            .find(|location| location.config_file().is_file())
            .or_else(|| locations.first())
            .ok_or_else(|| AdapterError::NoInstall {
                target: self.name.clone(),
            })?;
        let settings = location.config_file();
        let default_mlc = location.data_folder().join("mlc01");
        let text = match fs::read_to_string(&settings) {
            Ok(text) => text,
            // Cemu has not been run: it would use its defaults.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(WiiuStorage {
                    mlc: default_mlc,
                    game_paths: Vec::new(),
                    settings,
                });
            }
            Err(err) => {
                return Err(AdapterError::Io {
                    path: settings,
                    message: err.to_string(),
                });
            }
        };
        let file = XmlDocument::open(installs::CONFIG, &text)?;
        let key = |section: &str, name: &str| NativeKey::new(installs::CONFIG, Some(section), name);
        let mlc = file
            .text(&key("content", "mlc_path"))?
            .map(|path| path.trim().to_owned())
            .filter(|path| !path.is_empty())
            .map_or(default_mlc, PathBuf::from);
        let game_paths = file
            .texts(Some("content/GamePaths"), "Entry")?
            .into_iter()
            .map(|path| path.trim().to_owned())
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .collect();
        Ok(WiiuStorage {
            mlc,
            game_paths,
            settings,
        })
    }
}
