use std::fs;
use std::path::PathBuf;

use super::{CemuAdapter, installs};
use crate::adapters::AdapterError;
use crate::adapters::codec::XmlDocument;
use crate::intent::NativeKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiiuStorage {
    pub mlc: PathBuf,
    pub game_paths: Vec<PathBuf>,
    pub settings: PathBuf,
}

impl CemuAdapter {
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
