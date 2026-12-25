//! Reading a table file into [`VersionTables`].

use std::collections::BTreeMap;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::{
    Ability, DroppedKey, EnumTable, IdForm, KeyRename, Mirror, ScaleTable, SdlTable, TableError,
    VersionTables, WordTable,
};
use crate::adapters::version::{Version, VersionRange, VersionScheme};
use crate::intent::{NativeKey, Value};

pub(super) fn parse(scheme: VersionScheme, text: &str) -> Result<VersionTables, TableError> {
    let reader = Reader { scheme, text };
    let root = DeTable::parse(text).map_err(|e| {
        reader.error(
            e.span().map_or(0, |s| s.start),
            format!("not TOML: {}", e.message().trim()),
        )
    })?;
    let mut tables = VersionTables {
        scheme,
        enums: Vec::new(),
        scales: Vec::new(),
        words: Vec::new(),
        renames: Vec::new(),
        dropped: Vec::new(),
        id_forms: Vec::new(),
        mirrors: Vec::new(),
        sdl: Vec::new(),
        compressed: Vec::new(),
        abilities: Vec::new(),
    };
    // Each kind of table with the line its entries start on, to name them in an overlap.
    let mut enums = Vec::new();
    let mut scales = Vec::new();
    let mut words = Vec::new();
    let mut renames = Vec::new();
    let mut id_forms = Vec::new();
    let mut sdl = Vec::new();
    let mut compressed = Vec::new();
    let mut abilities = Vec::new();
    for (name, value) in root.get_ref().iter() {
        match name.get_ref().as_ref() {
            "enum" => {
                for entry in reader.entries(value)? {
                    let table = reader.enum_table(&entry)?;
                    enums.push((table.key.to_string(), table.range.clone(), entry.line));
                    tables.enums.push(table);
                }
            }
            "scale" => {
                for entry in reader.entries(value)? {
                    let table = reader.scale_table(&entry)?;
                    scales.push((table.key.to_string(), table.range.clone(), entry.line));
                    tables.scales.push(table);
                }
            }
            "word" => {
                for entry in reader.entries(value)? {
                    let table = reader.word_table(&entry)?;
                    words.push((table.key.to_string(), table.range.clone(), entry.line));
                    tables.words.push(table);
                }
            }
            "rename" => {
                for entry in reader.entries(value)? {
                    let rename = reader.rename(&entry)?;
                    renames.push((rename.key.to_string(), rename.range.clone(), entry.line));
                    tables.renames.push(rename);
                }
            }
            "dropped" => {
                for entry in reader.entries(value)? {
                    let dropped = reader.dropped(&entry)?;
                    if tables.dropped.iter().any(|d| d.key == dropped.key) {
                        return Err(TableError {
                            line: entry.line,
                            message: format!("`{}` is dropped twice", dropped.key),
                        });
                    }
                    tables.dropped.push(dropped);
                }
            }
            "id_form" => {
                for entry in reader.entries(value)? {
                    let form = reader.id_form(&entry)?;
                    id_forms.push((form.id.clone(), form.range.clone(), entry.line));
                    tables.id_forms.push(form);
                }
            }
            "mirror" => {
                for entry in reader.entries(value)? {
                    let mirror = reader.mirror(&entry)?;
                    if tables.mirrors.iter().any(|m| m.key == mirror.key) {
                        return Err(TableError {
                            line: entry.line,
                            message: format!("`{}` is mirrored twice", mirror.key),
                        });
                    }
                    if tables.mirrors.iter().any(|m| m.twin == mirror.twin) {
                        return Err(TableError {
                            line: entry.line,
                            message: format!("`{}` is the twin of two keys", mirror.twin),
                        });
                    }
                    tables.mirrors.push(mirror);
                }
            }
            "sdl" => {
                for entry in reader.entries(value)? {
                    let row = reader.sdl(&entry)?;
                    sdl.push(("sdl".to_owned(), row.range.clone(), entry.line));
                    tables.sdl.push(row);
                }
            }
            "compressed" => {
                for entry in reader.entries(value)? {
                    let fields = reader.fields("a compressed", &["from", "until"], &entry)?;
                    let range = reader.range(&fields, &entry)?;
                    compressed.push(("compressed".to_owned(), range.clone(), entry.line));
                    tables.compressed.push(range);
                }
            }
            "ability" => {
                for entry in reader.entries(value)? {
                    let (ability, range) = reader.ability(&entry)?;
                    abilities.push((ability.name().to_owned(), range.clone(), entry.line));
                    tables.abilities.push((ability, range));
                }
            }
            other => {
                return Err(reader.error(
                    name.span().start,
                    format!(
                        "unknown table `{other}`: expected enum, scale, word, rename, dropped, id_form, mirror, sdl, compressed or ability"
                    ),
                ));
            }
        }
    }
    for ranges in [
        enums, scales, words, renames, id_forms, sdl, compressed, abilities,
    ] {
        check_overlaps(&ranges)?;
    }
    Ok(tables)
}

/// Two ranges about the same subject may not hold the same version.
fn check_overlaps(ranges: &[(String, VersionRange, usize)]) -> Result<(), TableError> {
    for (i, (subject, range, line)) in ranges.iter().enumerate() {
        for (other_subject, other, other_line) in &ranges[..i] {
            if subject == other_subject && range.overlaps(other) {
                return Err(TableError {
                    line: *line,
                    message: format!(
                        "the ranges of `{subject}` overlap: the one at line {other_line} and this one"
                    ),
                });
            }
        }
    }
    Ok(())
}

/// One `[[...]]` entry: its fields, and the line it starts on.
struct Entry<'a> {
    fields: &'a DeTable<'a>,
    line: usize,
}

/// The fields every kind of entry may have, read once; a kind checks the ones it needs.
#[derive(Default)]
struct Fields {
    file: Option<String>,
    section: Option<String>,
    key: Option<String>,
    id: Option<String>,
    written_as: Option<String>,
    form: Option<String>,
    twin_file: Option<String>,
    twin_section: Option<String>,
    twin_key: Option<String>,
    values: Option<BTreeMap<String, Value>>,
    words: Option<Vec<String>>,
    major: Option<i64>,
    max: Option<i64>,
    hints: Option<Vec<(String, String)>>,
    name: Option<String>,
    from: Option<Version>,
    until: Option<Version>,
}

struct Reader<'a> {
    scheme: VersionScheme,
    text: &'a str,
}

impl Reader<'_> {
    fn error(&self, offset: usize, message: impl Into<String>) -> TableError {
        TableError {
            line: self.line(offset),
            message: message.into(),
        }
    }

    fn line(&self, offset: usize) -> usize {
        let end = offset.min(self.text.len());
        self.text.as_bytes()[..end]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1
    }

    fn entries<'t>(&self, value: &'t Spanned<DeValue<'t>>) -> Result<Vec<Entry<'t>>, TableError> {
        let DeValue::Array(items) = value.get_ref() else {
            return Err(self.error(value.span().start, "expected a list of [[...]] tables"));
        };
        items
            .iter()
            .map(|item| match item.get_ref() {
                DeValue::Table(fields) => Ok(Entry {
                    fields,
                    line: self.line(item.span().start),
                }),
                _ => Err(self.error(item.span().start, "expected a table")),
            })
            .collect()
    }

    /// Reads the fields of one entry of `kind`, refusing any that is not in `allowed`.
    fn fields(
        &self,
        kind: &str,
        allowed: &[&str],
        entry: &Entry<'_>,
    ) -> Result<Fields, TableError> {
        let mut out = Fields::default();
        for (name, value) in entry.fields.iter() {
            let name_text = name.get_ref().as_ref();
            if !allowed.contains(&name_text) {
                return Err(self.error(
                    name.span().start,
                    format!("unknown field `{name_text}` in {kind} table"),
                ));
            }
            match name_text {
                "file" => out.file = Some(self.string(name_text, value)?),
                "section" => out.section = Some(self.string(name_text, value)?),
                "key" => out.key = Some(self.string(name_text, value)?),
                "id" => out.id = Some(self.string(name_text, value)?),
                "written_as" => out.written_as = Some(self.string(name_text, value)?),
                "form" => out.form = Some(self.string(name_text, value)?),
                "twin_file" => out.twin_file = Some(self.string(name_text, value)?),
                "twin_section" => out.twin_section = Some(self.string(name_text, value)?),
                "twin_key" => out.twin_key = Some(self.string(name_text, value)?),
                "values" => out.values = Some(self.values(value)?),
                "words" => out.words = Some(self.words(value)?),
                "major" => out.major = Some(self.integer(name_text, value)?),
                "max" => out.max = Some(self.integer(name_text, value)?),
                "hints" => out.hints = Some(self.hints(value)?),
                "name" => out.name = Some(self.string(name_text, value)?),
                "from" => out.from = Some(self.version(name_text, value)?),
                _ => out.until = Some(self.version(name_text, value)?),
            }
        }
        Ok(out)
    }

    fn range(&self, fields: &Fields, entry: &Entry<'_>) -> Result<VersionRange, TableError> {
        if let (Some(from), Some(until)) = (&fields.from, &fields.until)
            && from >= until
        {
            return Err(TableError {
                line: entry.line,
                message: "the range holds no version: `from` must be before `until`".into(),
            });
        }
        Ok(VersionRange {
            from: fields.from.clone(),
            until: fields.until.clone(),
        })
    }

    fn need<T>(
        &self,
        kind: &str,
        field: &str,
        value: Option<T>,
        entry: &Entry<'_>,
    ) -> Result<T, TableError> {
        value.ok_or_else(|| TableError {
            line: entry.line,
            message: format!("{kind} table needs `{field}`"),
        })
    }

    fn enum_table(&self, entry: &Entry<'_>) -> Result<EnumTable, TableError> {
        let kind = "an enum";
        let allowed = ["file", "section", "key", "values", "from", "until"];
        let fields = self.fields(kind, &allowed, entry)?;
        let range = self.range(&fields, entry)?;
        let file = self.need(kind, "file", fields.file, entry)?;
        let key = self.need(kind, "key", fields.key, entry)?;
        Ok(EnumTable {
            key: NativeKey::new(&file, fields.section.as_deref(), &key),
            range,
            values: self.need(kind, "values", fields.values, entry)?,
        })
    }

    fn scale_table(&self, entry: &Entry<'_>) -> Result<ScaleTable, TableError> {
        let kind = "a scale";
        let allowed = ["file", "section", "key", "max", "from", "until"];
        let fields = self.fields(kind, &allowed, entry)?;
        let range = self.range(&fields, entry)?;
        let file = self.need(kind, "file", fields.file, entry)?;
        let key = self.need(kind, "key", fields.key, entry)?;
        let max = self.need(kind, "max", fields.max, entry)?;
        let max = u32::try_from(max)
            .ok()
            .filter(|max| *max > 0)
            .ok_or_else(|| TableError {
                line: entry.line,
                message: "`max` is a whole number above 0".into(),
            })?;
        Ok(ScaleTable {
            key: NativeKey::new(&file, fields.section.as_deref(), &key),
            range,
            max,
        })
    }

    fn word_table(&self, entry: &Entry<'_>) -> Result<WordTable, TableError> {
        let kind = "a word";
        let allowed = ["file", "section", "key", "words", "from", "until"];
        let fields = self.fields(kind, &allowed, entry)?;
        let range = self.range(&fields, entry)?;
        let file = self.need(kind, "file", fields.file, entry)?;
        let key = self.need(kind, "key", fields.key, entry)?;
        Ok(WordTable {
            key: NativeKey::new(&file, fields.section.as_deref(), &key),
            range,
            words: self.need(kind, "words", fields.words, entry)?,
        })
    }

    fn rename(&self, entry: &Entry<'_>) -> Result<KeyRename, TableError> {
        let kind = "a rename";
        let allowed = ["file", "section", "key", "written_as", "from", "until"];
        let fields = self.fields(kind, &allowed, entry)?;
        let range = self.range(&fields, entry)?;
        let file = self.need(kind, "file", fields.file, entry)?;
        let key = self.need(kind, "key", fields.key, entry)?;
        Ok(KeyRename {
            key: NativeKey::new(&file, fields.section.as_deref(), &key),
            range,
            written_as: self.need(kind, "written_as", fields.written_as, entry)?,
        })
    }

    fn dropped(&self, entry: &Entry<'_>) -> Result<DroppedKey, TableError> {
        let kind = "a dropped";
        let fields = self.fields(kind, &["file", "section", "key", "from"], entry)?;
        let file = self.need(kind, "file", fields.file, entry)?;
        let key = self.need(kind, "key", fields.key, entry)?;
        Ok(DroppedKey {
            key: NativeKey::new(&file, fields.section.as_deref(), &key),
            from: self.need(kind, "from", fields.from, entry)?,
        })
    }

    fn mirror(&self, entry: &Entry<'_>) -> Result<Mirror, TableError> {
        let kind = "a mirror";
        let allowed = [
            "file",
            "section",
            "key",
            "twin_file",
            "twin_section",
            "twin_key",
        ];
        let fields = self.fields(kind, &allowed, entry)?;
        let file = self.need(kind, "file", fields.file, entry)?;
        let key = self.need(kind, "key", fields.key, entry)?;
        let twin_file = self.need(kind, "twin_file", fields.twin_file, entry)?;
        let twin_key = self.need(kind, "twin_key", fields.twin_key, entry)?;
        Ok(Mirror {
            key: NativeKey::new(&file, fields.section.as_deref(), &key),
            twin: NativeKey::new(&twin_file, fields.twin_section.as_deref(), &twin_key),
        })
    }

    fn sdl(&self, entry: &Entry<'_>) -> Result<SdlTable, TableError> {
        let kind = "an sdl";
        let fields = self.fields(kind, &["major", "hints", "from", "until"], entry)?;
        let range = self.range(&fields, entry)?;
        let major = match self.need(kind, "major", fields.major, entry)? {
            2 => 2,
            3 => 3,
            _ => {
                return Err(TableError {
                    line: entry.line,
                    message: "`major` must be 2 or 3: the SDL the emulator reads input through"
                        .into(),
                });
            }
        };
        Ok(SdlTable {
            range,
            major,
            hints: fields.hints.unwrap_or_default(),
        })
    }

    fn ability(&self, entry: &Entry<'_>) -> Result<(Ability, VersionRange), TableError> {
        let kind = "an ability";
        let fields = self.fields(kind, &["name", "from", "until"], entry)?;
        let range = self.range(&fields, entry)?;
        let name = self.need(kind, "name", fields.name, entry)?;
        let ability = Ability::named(&name).ok_or_else(|| TableError {
            line: entry.line,
            message: format!(
                "unknown ability `{name}`: expected {}",
                Ability::ALL.map(Ability::name).join(" or ")
            ),
        })?;
        Ok((ability, range))
    }

    fn id_form(&self, entry: &Entry<'_>) -> Result<IdForm, TableError> {
        let kind = "an id_form";
        let fields = self.fields(kind, &["id", "form", "from", "until"], entry)?;
        let range = self.range(&fields, entry)?;
        Ok(IdForm {
            id: self.need(kind, "id", fields.id, entry)?,
            range,
            form: self.need(kind, "form", fields.form, entry)?,
        })
    }

    fn string(&self, name: &str, value: &Spanned<DeValue<'_>>) -> Result<String, TableError> {
        match value.get_ref() {
            DeValue::String(text) => Ok(text.to_string()),
            _ => Err(self.error(value.span().start, format!("`{name}` must be a string"))),
        }
    }

    fn integer(&self, name: &str, value: &Spanned<DeValue<'_>>) -> Result<i64, TableError> {
        match value.get_ref() {
            DeValue::Integer(n) => n
                .to_string()
                .parse()
                .map_err(|_| self.error(value.span().start, "number out of range")),
            _ => Err(self.error(value.span().start, format!("`{name}` must be a number"))),
        }
    }

    /// A list of `NAME=VALUE` strings.
    fn hints(&self, value: &Spanned<DeValue<'_>>) -> Result<Vec<(String, String)>, TableError> {
        let DeValue::Array(items) = value.get_ref() else {
            return Err(self.error(value.span().start, "`hints` must be a list of strings"));
        };
        items
            .iter()
            .map(|item| {
                let text = self.string("hints", item)?;
                match text.split_once('=') {
                    Some((name, value)) if !name.is_empty() => {
                        Ok((name.to_owned(), value.to_owned()))
                    }
                    _ => Err(self.error(
                        item.span().start,
                        format!("`{text}` is not a hint: write it NAME=VALUE"),
                    )),
                }
            })
            .collect()
    }

    fn version(&self, name: &str, value: &Spanned<DeValue<'_>>) -> Result<Version, TableError> {
        let text = self.string(name, value)?;
        self.scheme.parse(&text).ok_or_else(|| {
            self.error(
                value.span().start,
                format!(
                    "`{text}` is not a version in this adapter's scheme ({:?})",
                    self.scheme
                ),
            )
        })
    }

    fn words(&self, value: &Spanned<DeValue<'_>>) -> Result<Vec<String>, TableError> {
        let DeValue::Array(items) = value.get_ref() else {
            return Err(self.error(value.span().start, "`words` must be a list of strings"));
        };
        items
            .iter()
            .map(|item| self.string("words", item))
            .collect()
    }

    fn values(&self, value: &Spanned<DeValue<'_>>) -> Result<BTreeMap<String, Value>, TableError> {
        let DeValue::Table(table) = value.get_ref() else {
            return Err(self.error(
                value.span().start,
                "`values` must be a table of name = value",
            ));
        };
        table
            .iter()
            .map(|(name, value)| {
                let value = match value.get_ref() {
                    DeValue::Integer(n) => n
                        .to_string()
                        .parse()
                        .map(Value::Integer)
                        .map_err(|_| self.error(value.span().start, "number out of range"))?,
                    DeValue::String(text) => Value::String(text.to_string()),
                    _ => {
                        return Err(self.error(
                            value.span().start,
                            "an enum value is an integer or a string",
                        ));
                    }
                };
                Ok((name.get_ref().to_string(), value))
            })
            .collect()
    }
}
