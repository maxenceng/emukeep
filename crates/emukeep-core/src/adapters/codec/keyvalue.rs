//! The line-based formats: Qt-INI, plain INI and RetroArch cfg.
//!
//! One scanner indexes every line with its byte span; the dialects differ only in how a value is
//! written (quotes, escapes, `@Variant`), whether sections exist, and whether Qt's
//! `key\default` companion line is kept in step.

use std::ops::Range;

use crate::intent::{NativeKey, Value};

use super::error::CodecError;
use super::text::{bom_len, eol_of, line_next, line_of, splice, trim_cr};
use super::{Codec, qt, scalar};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Ini,
    Qt,
    /// Qt-INI as Eden writes a game's own file: each setting is `key\use_global`, `key\default`
    /// and the key, and the game follows the global value unless `use_global` is `false`.
    QtGame,
    RetroArch,
}

impl Dialect {
    fn comment(self, first: char) -> bool {
        match self {
            Self::RetroArch => first == '#',
            Self::Ini | Self::Qt | Self::QtGame => first == '#' || first == ';',
        }
    }

    /// The separator a file with no entries to copy from gets, around the `=`.
    fn default_separator(self) -> (&'static str, &'static str) {
        match self {
            Self::Ini | Self::RetroArch => (" ", " "),
            Self::Qt | Self::QtGame => ("", ""),
        }
    }

    /// The text a raw value stands for.
    fn decode(self, raw: &str) -> String {
        match self {
            Self::Ini => raw.to_owned(),
            Self::Qt | Self::QtGame => qt::decode(raw),
            Self::RetroArch => raw
                .strip_prefix('"')
                .and_then(|r| r.strip_suffix('"'))
                .unwrap_or(raw)
                .to_owned(),
        }
    }

    /// A value as written; `quoted` is whether the entry it replaces, or sits beside, is quoted,
    /// and `like` a boolean written beside it, whose capitals (`True`, as Dolphin writes) are
    /// copied.
    fn encode(self, value: &Value, quoted: bool, like: Option<&str>) -> String {
        match self {
            Self::Ini => match (value, like) {
                (Value::Boolean(b), Some(like)) => bool_like(*b, like),
                _ => scalar::render(value),
            },
            Self::Qt | Self::QtGame => qt::encode(value, quoted),
            Self::RetroArch => {
                let text = scalar::render(value);
                if quoted { format!("\"{text}\"") } else { text }
            }
        }
    }

    /// Whether the file already holds the value; Dolphin's `True` is the boolean `true`.
    fn holds(self, value: &Value, decoded: &str) -> bool {
        match (self, value) {
            (Self::Ini, Value::Boolean(b)) => {
                decoded.eq_ignore_ascii_case(if *b { "true" } else { "false" })
            }
            _ => scalar::same_as_text(value, decoded),
        }
    }

    fn is_quoted(self, raw: &str) -> bool {
        match self {
            Self::Ini => false,
            Self::Qt | Self::QtGame => qt::is_quoted(raw),
            Self::RetroArch => raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"'),
        }
    }

    /// What an entry beside which a new one is written looks like, when the file has none.
    fn quotes_by_default(self) -> bool {
        self == Self::RetroArch
    }
}

#[derive(Debug)]
struct Line {
    start: usize,
    /// Where the next line begins.
    next: usize,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Blank,
    Comment,
    Section(String),
    Entry(Entry),
    /// A line an INI file holds that is not an entry, such as a Dolphin Gecko code.
    Other,
}

#[derive(Debug)]
struct Entry {
    section: Option<String>,
    key: String,
    key_start: usize,
    key_end: usize,
    eq: usize,
    val_start: usize,
    val_end: usize,
}

pub(super) struct KeyValueFile {
    dialect: Dialect,
    file: String,
    text: String,
    lines: Vec<Line>,
}

impl KeyValueFile {
    pub(super) fn open(dialect: Dialect, file: &str, text: &str) -> Result<Self, CodecError> {
        let lines = scan(dialect, file, text)?;
        Ok(Self {
            dialect,
            file: file.to_owned(),
            text: text.to_owned(),
            lines,
        })
    }

    fn rescan(&mut self) -> Result<(), CodecError> {
        self.lines = scan(self.dialect, &self.file, &self.text)?;
        Ok(())
    }

    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.lines.iter().filter_map(|line| match &line.kind {
            Kind::Entry(entry) => Some(entry),
            _ => None,
        })
    }

    fn entry(&self, ix: usize) -> Option<&Entry> {
        match &self.lines[ix].kind {
            Kind::Entry(entry) => Some(entry),
            _ => None,
        }
    }

    fn check_section(&self, key: &NativeKey) -> Result<(), CodecError> {
        if self.dialect == Dialect::RetroArch && key.section.is_some() {
            return Err(CodecError::new(
                &self.file,
                "RetroArch cfg files have no sections",
            ));
        }
        Ok(())
    }

    /// The line of the entry, refusing a key that appears twice in its section.
    fn find(&self, section: Option<&str>, key: &str) -> Result<Option<usize>, CodecError> {
        let mut found: Option<usize> = None;
        for (ix, line) in self.lines.iter().enumerate() {
            let Kind::Entry(entry) = &line.kind else {
                continue;
            };
            if entry.key != key || entry.section.as_deref() != section {
                continue;
            }
            if let Some(first) = found {
                let place = section
                    .map_or_else(|| "the top level".to_owned(), |s| format!("section [{s}]"));
                return Err(CodecError::between(
                    &self.file,
                    line_of(&self.text, self.lines[first].start),
                    line_of(&self.text, line.start),
                    format!("`{key}` appears twice in {place}"),
                ));
            }
            found = Some(ix);
        }
        Ok(found)
    }

    /// Every line of `key` in `section`, in the file's order: a key repeated to bind it more than
    /// once is on several.
    fn lines_of(&self, section: Option<&str>, key: &str) -> Vec<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                matches!(&line.kind, Kind::Entry(e) if e.key == key && e.section.as_deref() == section)
            })
            .map(|(ix, _)| ix)
            .collect()
    }

    fn raw(&self, entry: &Entry) -> &str {
        &self.text[entry.val_start..entry.val_end]
    }

    /// Writes `bodies` as whole lines at `pos`, a line boundary.
    fn insert_lines(&mut self, pos: usize, bodies: &[String]) -> Result<(), CodecError> {
        let eol = eol_of(&self.text);
        let joined = bodies.join(eol);
        let at_unterminated_end =
            pos == self.text.len() && !self.text.is_empty() && !self.text.ends_with('\n');
        let insertion = if at_unterminated_end {
            format!("{eol}{joined}")
        } else {
            format!("{joined}{eol}")
        };
        splice(&mut self.text, pos..pos, &insertion);
        self.rescan()
    }

    /// How the entries beside a new one in `section` are written, to copy.
    fn style(&self, section: Option<&str>) -> Style {
        let beside = self
            .lines
            .iter()
            .rev()
            .find_map(|l| match &l.kind {
                Kind::Entry(e) if e.section.as_deref() == section => Some((l, e)),
                _ => None,
            })
            .or_else(|| {
                self.lines.iter().rev().find_map(|l| match &l.kind {
                    Kind::Entry(e) => Some((l, e)),
                    _ => None,
                })
            });
        let boolean = self.lines.iter().rev().find_map(|l| match &l.kind {
            Kind::Entry(e) if e.section.as_deref() == section => {
                let raw = self.raw(e);
                (raw.eq_ignore_ascii_case("true") || raw.eq_ignore_ascii_case("false"))
                    .then(|| raw.to_owned())
            }
            _ => None,
        });
        match beside {
            Some((line, e)) => Style {
                boolean,
                indent: self.text[line.start + bom_at(&self.text, line.start)..e.key_start]
                    .to_owned(),
                before: self.text[e.key_end..e.eq].to_owned(),
                after: self.text[e.eq + 1..e.val_start].to_owned(),
                quoted: self.dialect.is_quoted(self.raw(e)),
            },
            None => {
                let (before, after) = self.dialect.default_separator();
                Style {
                    boolean,
                    indent: String::new(),
                    before: before.to_owned(),
                    after: after.to_owned(),
                    quoted: self.dialect.quotes_by_default(),
                }
            }
        }
    }

    /// Whether the entries of `section` write `key\default` before the key. Qt files differ.
    fn default_comes_first(&self, section: Option<&str>) -> bool {
        for (ix, line) in self.lines.iter().enumerate() {
            let Kind::Entry(e) = &line.kind else { continue };
            if e.section.as_deref() != section {
                continue;
            }
            if let Some(base) = e.key.strip_suffix("\\default") {
                let base_ix = self.lines.iter().position(|l| {
                    matches!(&l.kind, Kind::Entry(b) if b.key == base && b.section.as_deref() == section)
                });
                if let Some(base_ix) = base_ix {
                    return ix < base_ix;
                }
            }
        }
        false
    }

    fn add(&mut self, key: &NativeKey, value: &Value, pin: bool) -> Result<(), CodecError> {
        let section = key.section.as_deref();
        let style = self.style(section);
        let encoded = self
            .dialect
            .encode(value, style.quoted, style.boolean.as_deref());
        let mut bodies = vec![style.body(&key.key, &encoded)];
        if pin {
            let default = style.body(&format!("{}\\default", key.key), "false");
            if self.default_comes_first(section) {
                bodies.insert(0, default);
            } else {
                bodies.push(default);
            }
        }
        match self.insertion_point(section) {
            Some(pos) => self.insert_lines(pos, &bodies),
            None => self.append_section(section, &bodies),
        }
    }

    /// Where new entries of `section` go: after its last entry, or after its header when it
    /// has none. `None` when the section is not in the file.
    fn insertion_point(&self, section: Option<&str>) -> Option<usize> {
        let last_entry = self
            .lines
            .iter()
            .rev()
            .find(|l| matches!(&l.kind, Kind::Entry(e) if e.section.as_deref() == section));
        if let Some(line) = last_entry {
            return Some(line.next);
        }
        match section {
            Some(name) => self
                .lines
                .iter()
                .rev()
                .find(|l| matches!(&l.kind, Kind::Section(s) if s == name))
                .map(|l| l.next),
            None => {
                let leading_comments = self
                    .lines
                    .iter()
                    .take_while(|l| matches!(l.kind, Kind::Comment))
                    .last();
                Some(leading_comments.map_or_else(|| bom_len(&self.text), |l| l.next))
            }
        }
    }

    fn append_section(
        &mut self,
        section: Option<&str>,
        bodies: &[String],
    ) -> Result<(), CodecError> {
        let eol = eol_of(&self.text);
        let mut tail = String::new();
        let unterminated = !self.text.is_empty() && !self.text.ends_with('\n');
        if unterminated {
            tail.push_str(eol);
        }
        if self.blank_before_last_header() && !self.last_line_blank() {
            tail.push_str(eol);
        }
        if let Some(name) = section {
            tail.push_str(&format!("[{name}]{eol}"));
        }
        tail.push_str(&bodies.join(eol));
        if !unterminated {
            tail.push_str(eol);
        }
        let end = self.text.len();
        splice(&mut self.text, end..end, &tail);
        self.rescan()
    }

    fn blank_before_last_header(&self) -> bool {
        let last = self
            .lines
            .iter()
            .rposition(|l| matches!(l.kind, Kind::Section(_)));
        matches!(last, Some(ix) if ix > 0 && matches!(self.lines[ix - 1].kind, Kind::Blank))
    }

    fn last_line_blank(&self) -> bool {
        matches!(self.lines.last().map(|l| &l.kind), Some(Kind::Blank))
    }

    fn replace_value(&mut self, ix: usize, new_raw: &str) -> Result<(), CodecError> {
        let Some(entry) = self.entry(ix) else {
            return Ok(());
        };
        let range: Range<usize> = entry.val_start..entry.val_end;
        splice(&mut self.text, range, new_raw);
        self.rescan()
    }

    /// Qt: whether `key\default` is `true`, so Qt ignores the value written and the emulator uses
    /// its own default. A `key\default` entry is itself never ignored.
    fn ignores_value(&self, section: Option<&str>, key: &str) -> Result<bool, CodecError> {
        if self.dialect != Dialect::Qt || key.ends_with("\\default") {
            return Ok(false);
        }
        let Some(ix) = self.find(section, &format!("{key}\\default"))? else {
            return Ok(false);
        };
        Ok(self.entry(ix).is_some_and(|e| {
            self.dialect
                .decode(self.raw(e))
                .eq_ignore_ascii_case("true")
        }))
    }

    /// Qt: makes sure `key\default=false` sits beside the key, so the value is not ignored.
    fn pin(&mut self, section: Option<&str>, key: &str) -> Result<(), CodecError> {
        let default_key = format!("{key}\\default");
        match self.find(section, &default_key)? {
            Some(ix) => {
                let Some(entry) = self.entry(ix) else {
                    return Ok(());
                };
                if self.dialect.decode(self.raw(entry)) != "false" {
                    self.replace_value(ix, "false")?;
                }
                Ok(())
            }
            None => {
                let Some(key_ix) = self.find(section, key)? else {
                    return Ok(());
                };
                let style = self.style(section);
                let body = style.body(&default_key, "false");
                let key_line = &self.lines[key_ix];
                if self.default_comes_first(section) {
                    let pos = key_line.start + bom_at(&self.text, key_line.start);
                    let eol = eol_of(&self.text);
                    splice(&mut self.text, pos..pos, &format!("{body}{eol}"));
                    self.rescan()
                } else {
                    let pos = key_line.next;
                    self.insert_lines(pos, &[body])
                }
            }
        }
    }
}

/// `true` or `false` capitalised like `like`.
fn bool_like(value: bool, like: &str) -> String {
    let word = if value { "true" } else { "false" };
    if !(like.eq_ignore_ascii_case("true") || like.eq_ignore_ascii_case("false")) {
        return word.to_owned();
    }
    if like.chars().all(|c| c.is_ascii_uppercase()) {
        word.to_uppercase()
    } else if like.starts_with(|c: char| c.is_ascii_uppercase()) {
        let mut chars = word.chars();
        chars.next().map_or_else(String::new, |f| {
            f.to_ascii_uppercase().to_string() + chars.as_str()
        })
    } else {
        word.to_owned()
    }
}

/// How a new entry is laid out, copied from the entries beside it.
struct Style {
    /// A boolean written beside it, to copy the capitals of.
    boolean: Option<String>,
    indent: String,
    before: String,
    after: String,
    quoted: bool,
}

impl Style {
    fn body(&self, key: &str, value: &str) -> String {
        format!("{}{key}{}={}{value}", self.indent, self.before, self.after)
    }
}

/// A line's offset past the byte order mark when it is the first one.
fn bom_at(text: &str, line_start: usize) -> usize {
    if line_start == 0 { bom_len(text) } else { 0 }
}

/// The name in `line`, a section header; `None` when its `]` is missing. A plain INI header may
/// have a comment after it.
fn header_name(dialect: Dialect, line: &str) -> Option<&str> {
    let inner = line.trim_end().strip_prefix('[')?;
    if dialect == Dialect::Ini
        && let Some((name, after)) = inner.split_once(']')
        && after.trim_start().starts_with(|c| dialect.comment(c))
    {
        return Some(name);
    }
    inner.strip_suffix(']')
}

fn scan(dialect: Dialect, file: &str, text: &str) -> Result<Vec<Line>, CodecError> {
    let mut lines = Vec::new();
    let mut section: Option<String> = None;
    let mut start = 0;
    while start < text.len() {
        let next = line_next(text, start);
        let terminated = text[..next].ends_with('\n');
        let end = if terminated {
            trim_cr(text, next - 1)
        } else {
            next
        };
        let begin = start + bom_at(text, start);
        let content = &text[begin..end];
        let trimmed = content.trim_start_matches([' ', '\t']);
        let lead = begin + (content.len() - trimmed.len());
        let number = || line_of(text, start);

        let kind = if trimmed.trim_end().is_empty() {
            Kind::Blank
        } else if trimmed.chars().next().is_some_and(|c| dialect.comment(c)) {
            Kind::Comment
        } else if trimmed.starts_with('[') && dialect != Dialect::RetroArch {
            let name = header_name(dialect, trimmed).ok_or_else(|| {
                CodecError::at(file, number(), "section header is missing its `]`")
            })?;
            section = Some(name.to_owned());
            Kind::Section(name.to_owned())
        } else if let Some(eq_rel) = trimmed.find('=') {
            let eq = lead + eq_rel;
            let key = text[lead..eq].trim_end_matches([' ', '\t']);
            if key.is_empty() {
                return Err(CodecError::at(
                    file,
                    number(),
                    "entry has no key before the `=`",
                ));
            }
            let after = &text[eq + 1..end];
            let value = after.trim_start_matches([' ', '\t']);
            let val_start = end - value.len();
            let val_end = val_start + value.trim_end().len();
            Kind::Entry(Entry {
                section: section.clone(),
                key: key.to_owned(),
                key_start: lead,
                key_end: lead + key.len(),
                eq,
                val_start,
                val_end,
            })
        } else if dialect == Dialect::Ini {
            Kind::Other
        } else {
            return Err(CodecError::at(
                file,
                number(),
                "expected `key=value`, a comment or a blank line",
            ));
        };
        lines.push(Line { start, next, kind });
        start = next;
    }
    Ok(lines)
}

impl Codec for KeyValueFile {
    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        if self.dialect == Dialect::QtGame {
            return self.get_game(key);
        }
        self.check_section(key)?;
        let section = key.section.as_deref();
        let Some(ix) = self.find(section, &key.key)? else {
            return Ok(None);
        };
        if self.ignores_value(section, &key.key)? {
            return Ok(None);
        }
        Ok(self
            .entry(ix)
            .map(|e| scalar::infer(&self.dialect.decode(self.raw(e)))))
    }

    fn get_saved(&self, key: &NativeKey) -> Result<(Option<Value>, bool), CodecError> {
        if self.dialect != Dialect::Qt {
            return Ok((self.get(key)?, false));
        }
        self.check_section(key)?;
        let section = key.section.as_deref();
        let Some(ix) = self.find(section, &key.key)? else {
            return Ok((None, false));
        };
        let value = self
            .entry(ix)
            .map(|e| scalar::infer(&self.dialect.decode(self.raw(e))));
        Ok((value, self.ignores_value(section, &key.key)?))
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        if self.dialect == Dialect::QtGame {
            return self.set_game(key, value);
        }
        self.check_section(key)?;
        let section = key.section.as_deref();
        let pin = self.dialect == Dialect::Qt && !key.key.ends_with("\\default");
        match self.find(section, &key.key)? {
            Some(ix) => {
                let Some(entry) = self.entry(ix) else {
                    return Ok(());
                };
                let raw = self.raw(entry);
                if !self.dialect.holds(value, &self.dialect.decode(raw)) {
                    let new = self
                        .dialect
                        .encode(value, self.dialect.is_quoted(raw), Some(raw));
                    self.replace_value(ix, &new)?;
                }
                if pin {
                    self.pin(section, &key.key)?;
                }
                Ok(())
            }
            None => self.add(key, value, pin),
        }
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        if self.dialect == Dialect::QtGame {
            return self.unset_game(key);
        }
        self.check_section(key)?;
        let section = key.section.as_deref();
        let Some(ix) = self.find(section, &key.key)? else {
            return Ok(());
        };
        let mut doomed = vec![ix];
        if self.dialect == Dialect::Qt
            && let Some(default) = self.find(section, &format!("{}\\default", key.key))?
        {
            doomed.push(default);
        }
        doomed.sort_unstable_by(|a, b| b.cmp(a));
        for line in doomed {
            let start = self.lines[line].start;
            let range = start + bom_at(&self.text, start)..self.lines[line].next;
            splice(&mut self.text, range, "");
            // Later lines moved; the indexes are only valid for lines before this one.
            self.lines.truncate(line);
        }
        self.rescan()
    }

    fn get_all(&self, key: &NativeKey) -> Result<Vec<Value>, CodecError> {
        if self.dialect != Dialect::Ini {
            return Ok(self.get(key)?.into_iter().collect());
        }
        Ok(self
            .lines_of(key.section.as_deref(), &key.key)
            .into_iter()
            .filter_map(|ix| self.entry(ix))
            .map(|e| scalar::infer(&self.dialect.decode(self.raw(e))))
            .collect())
    }

    fn set_all(&mut self, key: &NativeKey, values: &[Value]) -> Result<(), CodecError> {
        match (self.dialect, values) {
            (Dialect::Ini, _) => {}
            (_, []) => return self.unset(key),
            (_, [one]) => return self.set(key, one),
            _ => {
                return Err(CodecError::new(
                    &self.file,
                    format!("`{}` holds one value in this format", key.key),
                ));
            }
        }
        let section = key.section.as_deref();
        let held = self.lines_of(section, &key.key);
        let raw_held: Vec<&str> = held
            .iter()
            .filter_map(|ix| self.entry(*ix))
            .map(|e| self.raw(e))
            .collect();
        let wanted: Vec<String> = values
            .iter()
            .map(|value| self.dialect.encode(value, false, None))
            .collect();
        if raw_held == wanted.iter().map(String::as_str).collect::<Vec<_>>() {
            return Ok(());
        }
        let Some(&first) = held.first() else {
            for value in values {
                self.add(key, value, false)?;
            }
            return Ok(());
        };
        let style = self.style(section);
        let bodies: Vec<String> = wanted
            .iter()
            .map(|encoded| style.body(&key.key, encoded))
            .collect();
        let at = self.lines[first].start + bom_at(&self.text, self.lines[first].start);
        for &line in held.iter().rev() {
            let start = self.lines[line].start;
            let range = start + bom_at(&self.text, start)..self.lines[line].next;
            splice(&mut self.text, range, "");
        }
        self.rescan()?;
        if bodies.is_empty() {
            return Ok(());
        }
        self.insert_lines(at, &bodies)
    }

    fn render(&self) -> &str {
        &self.text
    }

    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open(self.dialect, &self.file, text)?))
    }

    fn holds_settings(&self) -> bool {
        // A game's Qt file keeps `key\use_global=true` for every setting that follows the global
        // one: those hold nothing, whatever value is left beside them.
        let follows_global = |key: &str| {
            self.dialect == Dialect::QtGame
                && self.entries().any(|other| {
                    other.key == format!("{key}\\use_global")
                        && self
                            .dialect
                            .decode(self.raw(other))
                            .eq_ignore_ascii_case("true")
                })
        };
        let companion = |key: &str| key.ends_with("\\default") || key.ends_with("\\use_global");
        self.lines.iter().any(|line| match &line.kind {
            Kind::Other => true,
            Kind::Entry(entry) => {
                !(self.dialect == Dialect::QtGame
                    && (companion(&entry.key) || follows_global(&entry.key)))
            }
            _ => false,
        })
    }

    fn keys(&self) -> Vec<NativeKey> {
        // Qt's `key\default` and a game's `key\use_global` only qualify the key beside them.
        let companion = |key: &str| key.ends_with("\\default") || key.ends_with("\\use_global");
        (0..self.lines.len())
            .filter_map(|ix| self.entry(ix))
            .filter(|entry| self.dialect != Dialect::Qt || !companion(&entry.key))
            .map(|entry| NativeKey::new("", entry.section.as_deref(), &entry.key))
            .collect()
    }
}

mod game;
#[cfg(test)]
mod game_tests;
#[cfg(test)]
mod tests;
