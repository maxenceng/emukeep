use crate::adapters::codec::{Codec, CodecError};
use crate::intent::{NativeKey, Value};

/// A content file held as text: it has no keys, so nothing is read or edited by key.
#[derive(Debug)]
pub(in crate::adapters) struct TextFile {
    file: String,
    text: String,
    placed: bool,
}

impl TextFile {
    /// A file placed whole from `files/`.
    pub fn new(file: &str, text: &str) -> Self {
        Self {
            file: file.to_owned(),
            text: text.to_owned(),
            placed: true,
        }
    }

    /// A file the user already has, edited in place: saving it writes through a symlink.
    pub fn edited(file: &str, text: &str) -> Self {
        Self {
            placed: false,
            ..Self::new(file, text)
        }
    }

    fn refuse(&self) -> CodecError {
        CodecError {
            file: self.file.clone(),
            line: None,
            also: None,
            message: "a content file holds text, not keys".to_owned(),
        }
    }
}

impl Codec for TextFile {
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

    fn is_content(&self) -> bool {
        self.placed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_content_file_renders_its_text_and_has_no_keys() {
        let mut file = TextFile::new("SLUS-21269_28703748.pnach", "[a]\n");
        let key = NativeKey::new("x", Some("s"), "k");
        assert_eq!(file.render(), "[a]\n");
        assert_eq!(file.get(&key), Ok(None));
        assert!(file.set(&key, &Value::Integer(1)).is_err());
        assert!(file.unset(&key).is_err());
    }
}
