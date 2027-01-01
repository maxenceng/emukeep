mod error;
mod json;
mod keyvalue;
mod path;
mod qt;
mod scalar;
mod shell;
mod text;
mod toml;
mod xml;
mod yaml;

pub use error::CodecError;
pub use json::{JsonString, json_strings};
pub(super) use path::join as section_of;
pub(super) use scalar::{infer as infer_value, same_as_text};
pub use xml::XmlDocument;
pub use yaml::{YamlValue, read_yaml};

use crate::intent::{NativeKey, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    QtIni,
    QtIniGame,
    Ini,
    RetroArchCfg,
    Xml,
    Json,
    Yaml,
    Toml,
    Shell,
}

pub trait Codec {
    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError>;

    fn get_saved(&self, key: &NativeKey) -> Result<(Option<Value>, bool), CodecError> {
        Ok((self.get(key)?, false))
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError>;

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError>;

    fn get_all(&self, key: &NativeKey) -> Result<Vec<Value>, CodecError> {
        Ok(self.get(key)?.into_iter().collect())
    }

    fn set_all(&mut self, key: &NativeKey, values: &[Value]) -> Result<(), CodecError> {
        match values {
            [] => self.unset(key),
            [one] => self.set(key, one),
            _ => Err(CodecError::new(
                "",
                format!(
                    "`{}` holds one value in this format, not {}",
                    key.key,
                    values.len()
                ),
            )),
        }
    }

    fn push_object(&mut self, section: &str) -> Result<(), CodecError> {
        Err(CodecError::new(
            "",
            format!("`{section}` is not a list this format can grow"),
        ))
    }

    fn set_list(&mut self, key: &NativeKey, _items: &[String]) -> Result<(), CodecError> {
        Err(CodecError::new(
            "",
            format!("`{}` cannot hold a list in this format", key.key),
        ))
    }

    fn render(&self) -> &str;

    fn reopen(&self, _text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Err(CodecError::new(
            "",
            "this file cannot be read back from other text",
        ))
    }

    fn keys(&self) -> Vec<NativeKey> {
        Vec::new()
    }

    fn holds_settings(&self) -> bool {
        !self.keys().is_empty()
    }

    fn is_content(&self) -> bool {
        false
    }
}

pub fn open(format: Format, file: &str, text: &str) -> Result<Box<dyn Codec>, CodecError> {
    Ok(match format {
        Format::QtIni => Box::new(keyvalue::KeyValueFile::open(
            keyvalue::Dialect::Qt,
            file,
            text,
        )?),
        Format::QtIniGame => Box::new(keyvalue::KeyValueFile::open(
            keyvalue::Dialect::QtGame,
            file,
            text,
        )?),
        Format::Ini => Box::new(keyvalue::KeyValueFile::open(
            keyvalue::Dialect::Ini,
            file,
            text,
        )?),
        Format::RetroArchCfg => Box::new(keyvalue::KeyValueFile::open(
            keyvalue::Dialect::RetroArch,
            file,
            text,
        )?),
        Format::Json => Box::new(json::JsonFile::open(file, text)?),
        Format::Toml => Box::new(toml::TomlFile::open(file, text)?),
        Format::Xml => Box::new(xml::XmlDocument::open(file, text)?),
        Format::Yaml => Box::new(yaml::YamlFile::open(file, text)?),
        Format::Shell => Box::new(shell::ShellFile::open(file, text)?),
    })
}
