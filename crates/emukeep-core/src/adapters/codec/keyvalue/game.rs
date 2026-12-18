//! Eden's own file for one game: every setting it can switch is three entries, `key\use_global`,
//! `key\default` and `key`, in that order (`Config::WriteSettingGeneric`). Eden reads the value
//! only when `use_global` is `false` and `default` is not `true`; a setting it does not write
//! for a game follows the global value. A set writes the three and an unset takes the setting
//! back to `use_global=true`, as Eden's unticked box does, so the game follows the global value.

use super::{CodecError, KeyValueFile};
use crate::adapters::codec::text::{bom_len, eol_of, splice};
use crate::intent::{NativeKey, Value};

const USE_GLOBAL: &str = "\\use_global";
const DEFAULT: &str = "\\default";

/// The lines of one setting: the index of each of its three entries, when it has them.
struct Setting {
    use_global: Option<usize>,
    default: Option<usize>,
    value: Option<usize>,
}

impl KeyValueFile {
    fn setting(&self, key: &NativeKey) -> Result<Setting, CodecError> {
        let section = key.section.as_deref();
        Ok(Setting {
            use_global: self.find(section, &format!("{}{USE_GLOBAL}", key.key))?,
            default: self.find(section, &format!("{}{DEFAULT}", key.key))?,
            value: self.find(section, &key.key)?,
        })
    }

    fn text_of(&self, ix: usize) -> Option<String> {
        self.entry(ix)
            .map(|entry| self.dialect.decode(self.raw(entry)))
    }

    pub(super) fn get_game(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        let line = self.setting(key)?;
        let own = line
            .use_global
            .and_then(|ix| self.text_of(ix))
            .is_some_and(|text| text.eq_ignore_ascii_case("false"));
        let is_default = line
            .default
            .and_then(|ix| self.text_of(ix))
            .is_some_and(|text| text.eq_ignore_ascii_case("true"));
        match line.value {
            Some(ix) if own && !is_default => Ok(self
                .entry(ix)
                .map(|e| super::scalar::infer(&self.dialect.decode(self.raw(e))))),
            _ => Ok(None),
        }
    }

    pub(super) fn set_game(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        let section = key.section.as_deref();
        let line = self.setting(key)?;
        let style = self.style(section);
        let write = |name: String, text: &str| style.body(&name, text);
        let names = (
            format!("{}{USE_GLOBAL}", key.key),
            format!("{}{DEFAULT}", key.key),
        );
        let encoded = match line.value.and_then(|ix| self.entry(ix)) {
            Some(entry) => {
                let raw = self.raw(entry);
                if self.dialect.holds(value, &self.dialect.decode(raw)) {
                    raw.to_owned()
                } else {
                    self.dialect
                        .encode(value, self.dialect.is_quoted(raw), Some(raw))
                }
            }
            None => self
                .dialect
                .encode(value, style.quoted, style.boolean.as_deref()),
        };
        // Whole lines in Eden's order. Lines that exist change their value where they are;
        // missing ones are added beside the ones that exist, or at the end of the section.
        for (ix, text) in [(line.use_global, "false"), (line.default, "false")] {
            if let Some(ix) = ix
                && self.text_of(ix).as_deref() != Some(text)
            {
                self.replace_value(ix, text)?;
            }
        }
        if let Some(ix) = line.value
            && self.text_of(ix).as_deref() != Some(&self.dialect.decode(&encoded))
        {
            self.replace_value(ix, &encoded)?;
        }
        if [line.use_global, line.default, line.value]
            .iter()
            .all(Option::is_none)
        {
            let bodies = [
                write(names.0, "false"),
                write(names.1, "false"),
                write(key.key.clone(), &encoded),
            ];
            return match self.insertion_point(section) {
                Some(pos) => self.insert_lines(pos, &bodies),
                None => self.append_section(section, &bodies),
            };
        }
        if line.use_global.is_none() {
            let at = line.default.or(line.value).map(|ix| self.start_of(ix));
            if let Some(at) = at {
                self.insert_before(at, &write(names.0, "false"))?;
            }
        }
        if line.default.is_none() {
            let value_at = self.find(section, &key.key)?;
            match value_at {
                Some(ix) => {
                    let at = self.start_of(ix);
                    self.insert_before(at, &write(names.1, "false"))?;
                }
                None => {
                    let after = self
                        .find(section, &format!("{}{USE_GLOBAL}", key.key))?
                        .map(|ix| self.lines[ix].next);
                    if let Some(at) = after {
                        self.insert_lines(at, &[write(names.1, "false")])?;
                    }
                }
            }
        }
        if line.value.is_none() {
            let after = self
                .find(section, &format!("{}{DEFAULT}", key.key))?
                .map(|ix| self.lines[ix].next);
            if let Some(at) = after {
                self.insert_lines(at, &[write(key.key.clone(), &encoded)])?;
            }
        }
        Ok(())
    }

    pub(super) fn unset_game(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        let section = key.section.as_deref();
        let line = self.setting(key)?;
        let Some(first) = [line.use_global, line.default, line.value]
            .into_iter()
            .flatten()
            .min()
        else {
            return Ok(());
        };
        let first_at = self.start_of(first);
        let mut doomed: Vec<usize> = [line.default, line.value].into_iter().flatten().collect();
        doomed.sort_unstable_by(|a, b| b.cmp(a));
        for ix in doomed {
            let start = self.start_of(ix);
            splice(&mut self.text, start..self.lines[ix].next, "");
            self.lines.truncate(ix);
        }
        self.rescan()?;
        let name = format!("{}{USE_GLOBAL}", key.key);
        match self.find(section, &name)? {
            Some(ix) => {
                if self.text_of(ix).as_deref() != Some("true") {
                    self.replace_value(ix, "true")?;
                }
                Ok(())
            }
            None => {
                let body = self.style(section).body(&name, "true");
                self.insert_before(first_at, &body)
            }
        }
    }

    /// Where line `ix` starts, past a byte order mark.
    fn start_of(&self, ix: usize) -> usize {
        let start = self.lines[ix].start;
        if start == 0 {
            bom_len(&self.text)
        } else {
            start
        }
    }

    /// Writes `body` as a line of its own at `pos`, the start of a line.
    fn insert_before(&mut self, pos: usize, body: &str) -> Result<(), CodecError> {
        let eol = eol_of(&self.text);
        splice(&mut self.text, pos..pos, &format!("{body}{eol}"));
        self.rescan()
    }
}
