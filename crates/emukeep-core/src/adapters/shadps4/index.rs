use crate::adapters::codec::{Codec, CodecError, json_strings};
use crate::intent::NativeKey;

pub(super) const FILE: &str = "files.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Index {
    files: Vec<(String, Vec<String>)>,
}

impl Index {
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
