//! The patch index of a patch folder, `files.json`: a JSON object that maps each patch file of
//! the folder to the serials it is loaded for (`{"Bloodborne.xml": ["CUSA00207", "CUSA03173"]}`).
//!
//! shadPS4 loads a patch file only through it. For a game it takes, in each folder, the first
//! file the index lists the serial under (the index is read as a map, so in the order of the
//! file names) and no other: a serial two files list is one whose patches depend on that order.

use crate::adapters::codec::{Codec, CodecError, json_strings};
use crate::intent::NativeKey;

/// The file's name in a patch folder.
pub(super) const FILE: &str = "files.json";

/// What a patch index says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Index {
    /// Each file with its serials, in the order of the file names, as shadPS4 takes them.
    files: Vec<(String, Vec<String>)>,
}

impl Index {
    /// The index `text`, which is `label` in a message. One that is not a JSON object of lists of
    /// strings is refused.
    pub fn read(label: &str, text: &str) -> Result<Self, CodecError> {
        let mut files: Vec<(String, Vec<String>)> = Vec::new();
        for string in json_strings(label, text)? {
            let [file, at] = string.path.as_slice() else {
                return Err(not_an_index(label));
            };
            if at.parse::<usize>().is_err() {
                return Err(not_an_index(label));
            }
            match files.iter_mut().find(|(known, _)| known == file) {
                Some((_, serials)) => serials.push(string.value),
                None => files.push((file.clone(), vec![string.value])),
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Self { files })
    }

    /// The files the index loads for `serial`, in the order shadPS4 takes them.
    pub fn files_for(&self, serial: &str) -> Vec<&str> {
        self.files
            .iter()
            .filter(|(_, serials)| serials.iter().any(|known| known == serial))
            .map(|(file, _)| file.as_str())
            .collect()
    }
}

fn not_an_index(label: &str) -> CodecError {
    CodecError {
        file: label.to_owned(),
        line: None,
        also: None,
        message: "is not a patch index: it maps each patch file to a list of serials".to_owned(),
    }
}

/// Makes the index in `codec` list `serials` for `file`, and keep every other entry.
pub(super) fn record(
    codec: &mut dyn Codec,
    label: &str,
    file: &str,
    serials: &[String],
) -> Result<(), CodecError> {
    codec.set_list(&NativeKey::new(label, None, file), serials)
}

#[cfg(test)]
mod tests;
