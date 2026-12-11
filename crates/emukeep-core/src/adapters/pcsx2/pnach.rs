//! `.pnach` files, as PCSX2 reads them (`pcsx2/Patch.cpp`, the same from v2.0.0 to v2.9.226):
//! which files are a game's, which patches or cheats are named in them, and when a file keeps
//! the patches PCSX2 ships from being used.
//!
//! A file is a list of patches, each a `[Name]` line and the lines under it. Lines before the
//! first name are unnamed patches, which PCSX2 always applies and cannot enable or disable by
//! name.

use crate::adapters::codec::{Codec, CodecError};
use crate::intent::{NativeKey, Value};

/// The line as PCSX2 reads it (`TrimPatchLine`): without surrounding whitespace, and without a
/// `//` comment, which starts anywhere in the line. What is left of the line before a trailing
/// comment is not trimmed again, so `[Name] // note` ends in a space and is not a name.
fn trimmed(line: &str) -> &str {
    let line = line.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\u{b}');
    match line.find("//") {
        Some(at) => &line[..at],
        None => line,
    }
}

/// The name a line gives a patch, as `ExtractPatchInfo` reads it: a line in brackets with
/// something between them.
fn header(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    (line.len() > 2).then_some(inner)
}

/// Whether `line` is a `key=value` line of `key` (`ParseAssignmentString`).
fn is_key(line: &str, key: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(found, _)| found.trim_matches(|c: char| c.is_ascii_whitespace()) == key)
}

/// The names of the patches `text` defines, in order, each once.
pub(super) fn names(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(name) = header(trimmed(line))
            && !found.iter().any(|known| known == name)
        {
            found.push(name.to_owned());
        }
    }
    found
}

/// Whether a `patch=` line comes before the first name (`PatchStringHasUnlabelledPatch`). When
/// any file of the game has one, PCSX2 does not use the patches it ships for the game, to avoid
/// applying a fix twice.
pub(super) fn has_unlabelled_patch(text: &str) -> bool {
    for line in text.lines() {
        let line = trimmed(line);
        if line.is_empty() {
            continue;
        }
        if header(line).is_some() {
            return false;
        }
        if is_key(line, "patch") {
            return true;
        }
    }
    false
}

/// Whether PCSX2 reads the file called `file_name` for the game with `serial` and `crc`: any file
/// called `<serial>_<crc>*.pnach` or `<crc>*.pnach` (`GetPnachTemplate`, `FindPatchFilesOnDisk`).
/// The comparison ignores case, as `StringUtil::WildcardMatch` does as PCSX2 calls it.
pub(super) fn is_for_game(file_name: &str, serial: &str, crc: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".pnach") else {
        return false;
    };
    let with_serial = format!(
        "{}_{}",
        serial.to_ascii_lowercase(),
        crc.to_ascii_lowercase()
    );
    stem.starts_with(&with_serial) || stem.starts_with(&crc.to_ascii_lowercase())
}

/// A `.pnach` file held as text: it has no keys, so nothing is read or edited by key.
#[derive(Debug)]
pub(super) struct PnachFile {
    file: String,
    text: String,
}

impl PnachFile {
    pub fn new(file: &str, text: &str) -> Self {
        Self {
            file: file.to_owned(),
            text: text.to_owned(),
        }
    }
}

impl Codec for PnachFile {
    fn get(&self, _: &NativeKey) -> Result<Option<Value>, CodecError> {
        Ok(None)
    }

    fn set(&mut self, _: &NativeKey, _: &Value) -> Result<(), CodecError> {
        Err(self.refuse())
    }

    fn unset(&mut self, _: &NativeKey) -> Result<(), CodecError> {
        Err(self.refuse())
    }

    fn render(&self) -> &str {
        &self.text
    }
}

impl PnachFile {
    fn refuse(&self) -> CodecError {
        CodecError {
            file: self.file.clone(),
            line: None,
            also: None,
            message: "a .pnach file holds patches, not keys".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests;
