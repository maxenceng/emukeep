use std::fs;
use std::path::PathBuf;

use super::{CONFIG, EdenAdapter, installs};
use crate::adapters::AdapterError;
use crate::adapters::codec::{self, Format};
use crate::adapters::version::{self, Version};
use crate::intent::{NativeKey, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchContent {
    pub version: Option<Version>,
    pub reads_compressed: bool,
    pub keys: PathBuf,
    pub content_folders: Vec<PathBuf>,
}

impl EdenAdapter {
    pub fn switch_content(&self) -> Result<SwitchContent, AdapterError> {
        let locations = installs::locations(&self.host);
        let location = locations
            .iter()
            .find(|location| location.config().is_file())
            .or_else(|| locations.first())
            .ok_or_else(|| AdapterError::NoInstall {
                target: self.name.clone(),
            })?;
        let version = location.install(self.runtime.as_ref()).version;
        Ok(SwitchContent {
            reads_compressed: version::eden()?.reads_compressed(version.as_ref()),
            version,
            keys: location.keys(),
            content_folders: content_folders(&location.config())?,
        })
    }
}

fn content_folders(config: &std::path::Path) -> Result<Vec<PathBuf>, AdapterError> {
    let text = match fs::read_to_string(config) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AdapterError::Io {
                path: config.to_owned(),
                message: err.to_string(),
            });
        }
    };
    let file = codec::open(Format::QtIni, CONFIG, &text)?;
    let key = |name: &str| NativeKey::new(CONFIG, Some("UI"), name);
    let size = match file.get(&key("Paths\\external_content_dirs\\size"))? {
        Some(Value::Integer(size)) => size,
        _ => return Ok(Vec::new()),
    };
    let mut folders = Vec::new();
    for at in 1..=size {
        let path = key(&format!("Paths\\external_content_dirs\\{at}\\path"));
        if let Some(Value::String(path)) = file.get(&path)?
            && !path.is_empty()
        {
            folders.push(PathBuf::from(path));
        }
    }
    Ok(folders)
}
