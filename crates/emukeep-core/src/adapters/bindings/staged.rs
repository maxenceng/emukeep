use std::path::PathBuf;

use crate::adapters::AdapterError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    pub path: PathBuf,
    pub original: Vec<u8>,
    pub bytes: Vec<u8>,
}

impl StagedFile {
    pub fn changed(&self) -> bool {
        self.bytes != self.original
    }

    pub fn save(&self) -> Result<(), AdapterError> {
        crate::adapters::write_file(&self.path, &self.bytes, false).map_err(|err| {
            AdapterError::Io {
                path: self.path.clone(),
                message: err.to_string(),
            }
        })
    }
}
