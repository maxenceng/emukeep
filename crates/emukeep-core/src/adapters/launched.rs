//! Reading the id of the game a launch starts, cheaply: from a ROM's name, a title id file, a
//! disc's header or the arguments. Nothing here opens a game's data beyond a few hundred bytes.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::AdapterError;

/// The base Switch title id (sixteen hex digits, `01` first, ending in `000`) that `text` holds
/// as a run of digits of exactly that length, in upper case. An update id (`...800`) is read as
/// its game's base id; a DLC id names no game and is passed over for the next one.
pub(super) fn switch_title_id(text: &str) -> Option<String> {
    let mut run = String::new();
    let mut found = None;
    for ch in text.chars().chain(std::iter::once('\0')) {
        if ch.is_ascii_hexdigit() {
            run.push(ch.to_ascii_uppercase());
            continue;
        }
        if found.is_none() && run.len() == 16 && run.starts_with("01") {
            found = match &run[13..] {
                "000" => Some(run.clone()),
                "800" => Some(format!("{}000", &run[..13])),
                _ => None,
            };
        }
        run.clear();
    }
    found
}

/// The base Switch title id of the game started with `rom` and `args`: the ROM's file name is
/// read first, then each argument.
pub(super) fn switch_title_id_of(rom: Option<&Path>, args: &[String]) -> Option<String> {
    rom.and_then(Path::file_name)
        .and_then(|name| switch_title_id(&name.to_string_lossy()))
        .or_else(|| args.iter().find_map(|arg| switch_title_id(arg)))
}

/// The Wii U title id in `text`: its first sixteen hex digits, whatever separates them, in lower
/// case, with an update (`0005000e`) or add-on (`0005000c`) id read as its game's (`00050000`).
pub(super) fn wiiu_title_id(text: &str) -> Option<String> {
    let digits: String = text
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(16)
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    if digits.len() != 16 {
        return None;
    }
    match &digits[..8] {
        "0005000e" | "0005000c" => Some(format!("00050000{}", &digits[8..])),
        _ => Some(digits),
    }
}

/// The first `count` bytes of the file at `path`, fewer when it is shorter.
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

/// The text of the file at `path`, which a title id file is.
pub(super) fn text_of(path: &Path) -> Result<String, AdapterError> {
    head(path, 4096).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}
