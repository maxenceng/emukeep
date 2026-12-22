//! A file with rewritten ids, in memory.

use std::path::PathBuf;

use crate::adapters::AdapterError;

/// A file whose ids were rewritten, as bytes: what was read, and what is to be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    pub path: PathBuf,
    /// The bytes as read, before any change.
    pub original: Vec<u8>,
    pub bytes: Vec<u8>,
}

impl StagedFile {
    /// Whether anything changed.
    pub fn changed(&self) -> bool {
        self.bytes != self.original
    }

    /// Replaces the file on disk as [`OpenFile::save`](crate::adapters::OpenFile::save) does: through
    /// a sibling renamed over it, writing through a symlink.
    pub fn save(&self) -> Result<(), AdapterError> {
        crate::adapters::write_file(&self.path, &self.bytes, false).map_err(|err| {
            AdapterError::Io {
                path: self.path.clone(),
                message: err.to_string(),
            }
        })
    }
}
