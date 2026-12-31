//! What `import` needs of Eden to place Switch downloads: where updates and DLC go (the first of
//! the external content folders in `qt-config.ini [UI]`, which Eden scans recursively), where its
//! keys are, and whether the installed build reads `.nsz` and `.xcz` as they are.

use std::fs;
use std::path::PathBuf;

use super::{CONFIG, EdenAdapter, installs};
use crate::adapters::AdapterError;
use crate::adapters::codec::{self, Format};
use crate::adapters::version::{self, Version};
use crate::intent::{NativeKey, Value};

/// Eden's side of a Switch import, for the install the adapter finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchContent {
    /// The version of the install, when it can be read.
    pub version: Option<Version>,
    /// Whether this version reads `.nsz` and `.xcz` as they are, when their NCZ are
    /// block-compressed: no Eden reads a solid one. A version that cannot be read does not.
    pub reads_compressed: bool,
    /// The folder the user's keys are in, which `nsz` is given to decompress with.
    pub keys: PathBuf,
    /// The external content folders as `qt-config.ini` lists them, in order. The first is where
    /// updates and DLC are placed.
    pub content_folders: Vec<PathBuf>,
}

impl EdenAdapter {
    /// Eden's folders and abilities for Switch downloads. With several installs, the first that
    /// has a `qt-config.ini` is the one (the first at all when none has): the order is the
    /// adapter's, AppImage, Flatpak, then native. Nothing is written.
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

/// The paths of `[UI] Paths\external_content_dirs\N\path`, for N from 1 to the listed size. A file
/// that is not there lists none: Eden has not been run.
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
