use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::AdapterError;
use super::switch_title::SwitchTitleId;
use super::wiiu_title::WiiuTitleId;

pub(super) fn switch_title_id(text: &str) -> Option<String> {
    SwitchTitleId::all_in(text)
        .find_map(|id| id.base())
        .map(|id| id.as_str().to_owned())
}

pub(super) fn switch_title_id_of(rom: Option<&Path>, args: &[String]) -> Option<String> {
    rom.and_then(Path::file_name)
        .and_then(|name| switch_title_id(&name.to_string_lossy()))
        .or_else(|| args.iter().find_map(|arg| switch_title_id(arg)))
}

pub(super) fn wiiu_title_id(text: &str) -> Option<String> {
    WiiuTitleId::first_in(text).map(|id| id.game().as_str().to_owned())
}

pub(super) fn head(path: &Path, count: u64) -> Result<Vec<u8>, AdapterError> {
    let io = |err: std::io::Error| AdapterError::Io {
        path: path.to_owned(),
        message: err.to_string(),
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io)?
        .take(count)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    Ok(bytes)
}

pub(super) fn text_of(path: &Path) -> Result<String, AdapterError> {
    head(path, 4096).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}
