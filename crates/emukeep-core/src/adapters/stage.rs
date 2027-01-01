use std::fs;
use std::io;
use std::path::Path;

use super::adapter::{Adapter, AdapterError, Install, OpenFile};
use crate::intent::{NativeEntry, Setting};

pub fn stage_entries(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[NativeEntry],
) -> Result<Vec<OpenFile>, AdapterError> {
    let mut files: Vec<(String, Vec<&NativeEntry>)> = Vec::new();
    for entry in entries.iter().filter(|e| e.target == adapter.target()) {
        match files.iter_mut().find(|(file, _)| *file == entry.key.file) {
            Some((_, group)) => group.push(entry),
            None => files.push((entry.key.file.clone(), vec![entry])),
        }
    }
    let mut staged = Vec::new();
    for (file, group) in &files {
        let mut open = adapter.open(install, file)?;
        for entry in group {
            match &entry.setting {
                Setting::Set(value) => open.codec.set(&entry.key, value)?,
                Setting::Unset => open.codec.unset(&entry.key)?,
            }
        }
        staged.push(open);
    }
    staged.retain(OpenFile::changed);
    Ok(staged)
}

impl OpenFile {
    pub fn save(&self) -> Result<(), AdapterError> {
        write_file(&self.path, self.codec.render(), self.codec.is_content()).map_err(|err| {
            AdapterError::Io {
                path: self.path.clone(),
                message: err.to_string(),
            }
        })
    }
}

pub(crate) fn write_file(
    path: &Path,
    text: impl AsRef<[u8]>,
    replace_link: bool,
) -> io::Result<()> {
    let replaced =
        replace_link && fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    let existing = path.exists() && !replaced;
    let path = &if existing {
        fs::canonicalize(path)?
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        path.to_path_buf()
    };
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file"))?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(name);
    temp_name.push(".emukeep-tmp");
    let temp = path.with_file_name(temp_name);
    let result = fs::write(&temp, text)
        .and_then(|()| {
            if existing {
                fs::set_permissions(&temp, fs::metadata(path)?.permissions())
            } else {
                Ok(())
            }
        })
        .and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
