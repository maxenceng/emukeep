//! Codecs: one per config format, each reading values and editing them in place.
//!
//! A codec scans a file into an index of its entries, each tied to the byte span it occupies.
//! An edit splices the spans it touches and nothing else is written again, so a file with no
//! edits renders byte-identical by construction, whatever its line endings, comments, spacing or
//! quirks. A refused file or edit renders nothing.
//!
//! Entries are addressed by the intent's [`NativeKey`]. In the flat formats (Qt-INI, INI,
//! RetroArch cfg) the section is a section header. In the nested ones (JSON, YAML, TOML, XML)
//! it is a `/`-separated path of names, where a numeric segment picks an array item (an
//! element among same-named siblings in XML), `~1` stands for `/` and `~0` for `~`; `None` is
//! the top level.
//!
//! Codecs work on text in memory. Reading and writing the file and choosing the codec for a
//! logical file belong to the adapter; the logical file name is only used in error messages.
//!
//! Dependencies: `toml_edit` for TOML, whose parser reports a span for every entry. The other
//! formats use small scanners of their own, because the real files hold a narrow subset of each
//! format and a general parser that re-serialises would not keep their bytes. Constructs a
//! scanner does not handle (YAML flow collections and anchors, for one) are refused with the
//! line, never edited by guesswork. A YAML file that is only read, as RPCS3's patch files are, goes
//! through [`read_yaml`], whose parser takes those constructs and edits nothing.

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

/// A config format a codec exists for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Qt's `QSettings` INI: `\` groups keys, `key\default` marks a default, `@Variant(...)`
    /// holds numbers.
    QtIni,
    /// Qt-INI as Eden writes a game's own file (`custom/<TITLEID>.ini`): a key counts only when
    /// its `key\use_global` is `false` and its `key\default` is not `true`. Setting writes the
    /// three lines in Eden's order; unsetting goes back to the global value.
    QtIniGame,
    /// Plain `[section]` and `key = value` INI, such as Dolphin, PCSX2 and DuckStation write.
    Ini,
    /// RetroArch's `key = "value"` files, core option files included. No sections.
    RetroArchCfg,
    Xml,
    Json,
    Yaml,
    Toml,
    /// Shell assignments, `KEY=value` one per line, as a script sources them: EmuDeck's
    /// `settings.sh`. No sections.
    Shell,
}

/// One config file held in memory, ready to read and edit.
///
/// Every method addresses an entry by [`NativeKey`]; the key's `file` is not consulted, the file
/// is the one the codec was opened on. The adapter resolves a logical file to the file it opens
/// (a per-game file, for one, is not named by the key alone), so checking that the key belongs
/// to this file is the adapter's job.
pub trait Codec {
    /// The value an entry holds, or `None` when it is absent (or a null). In Qt-INI a key whose
    /// `key\default` is `true` is `None` as well: Qt ignores the value written and the emulator
    /// uses its own default, which is also why `set` does not count it as held.
    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError>;

    /// What a program that saved this file left at an entry: the value written, and whether the
    /// format marks it as the program's own default (Qt-INI's `key\default=true`, which an
    /// emulator writes when the value is its default). [`get`](Self::get) hides such a value, as
    /// Qt does when it reads it; the program that saved it wrote its own default there, so that
    /// is the value it holds.
    fn get_saved(&self, key: &NativeKey) -> Result<(Option<Value>, bool), CodecError> {
        Ok((self.get(key)?, false))
    }

    /// Makes the entry hold `value`. A value it already holds, and that the format already
    /// honours, changes no bytes: in Qt-INI a held value whose `key\default` is `true` still gets
    /// `key\default=false` written, because Qt ignores the value until then. A missing entry is
    /// added at the end of its section, styled like the entries beside it.
    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError>;

    /// Removes the entry. An absent one changes nothing.
    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError>;

    /// Every value the entry holds, one per line it is on: a format that binds a key more than
    /// once repeats it (PCSX2's `Cross`, once for the keyboard and once for the pad). The one
    /// value the other formats hold, or none.
    fn get_all(&self, key: &NativeKey) -> Result<Vec<Value>, CodecError> {
        Ok(self.get(key)?.into_iter().collect())
    }

    /// Makes the entry hold exactly `values`, one per line, where its first line was; none removes
    /// it. Values it holds already change no byte. A format that holds one value per key refuses
    /// several.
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

    /// Appends an empty object to the list at `section`, whose members are then set by key: how a
    /// player's pad is added to a JSON list of them. A format with no lists refuses it.
    fn push_object(&mut self, section: &str) -> Result<(), CodecError> {
        Err(CodecError::new(
            "",
            format!("`{section}` is not a list this format can grow"),
        ))
    }

    /// Makes the entry hold exactly the list of strings `items`, added as a new entry or replacing
    /// the list the entry holds, in the format's own list syntax. Items it holds already change no
    /// byte. A format with no such list, and an entry that holds something other than a list,
    /// refuse.
    fn set_list(&mut self, key: &NativeKey, _items: &[String]) -> Result<(), CodecError> {
        Err(CodecError::new(
            "",
            format!("`{}` cannot hold a list in this format", key.key),
        ))
    }

    /// The file as it now stands.
    fn render(&self) -> &str;

    /// A codec of the same format on `text`, which is how a file is read back from another place
    /// once something else has written it: `check-update` reads the config a probed build saved.
    /// A codec that cannot says so.
    fn reopen(&self, _text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Err(CodecError::new(
            "",
            "this file cannot be read back from other text",
        ))
    }

    /// The keys the file holds, each with its section and with an empty `file`: what a build left
    /// in a config beyond what was staged. Empty for a format that does not list them.
    fn keys(&self) -> Vec<NativeKey> {
        Vec::new()
    }

    /// Whether the file still holds a setting, or content the emulator reads (a Dolphin code), as
    /// opposed to comments, blank lines and section headers only: `prune` deletes a per-game file
    /// that holds nothing once its keys are removed. A format that does not tell holds one when it
    /// lists any key.
    fn holds_settings(&self) -> bool {
        !self.keys().is_empty()
    }

    /// Whether the file is content placed whole from the intent's `files/` (a cheat, a patch, a
    /// preset), not a config the emulator edits. Saving content replaces what is at the path, a
    /// symlink included; saving a config writes through a link, as one kept on an SD card is
    /// meant to be.
    fn is_content(&self) -> bool {
        false
    }
}

/// Parses `text` as `format`. `file` is the logical file name, for error messages.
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
