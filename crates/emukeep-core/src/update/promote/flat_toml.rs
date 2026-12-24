//! The state files' TOML: tables of string fields, one table per emulator or per file, which is
//! all `installed.toml` and a backup's manifest hold.

use std::collections::BTreeMap;

use toml::de::{DeTable, DeValue};

/// Each table of `text`, by name, with its string fields. A field that is not a string, or a value
/// outside a table, is an error.
pub fn read(text: &str) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let root = DeTable::parse(text).map_err(|err| err.message().trim().to_owned())?;
    let mut tables = BTreeMap::new();
    for (name, value) in root.get_ref() {
        let name = name.get_ref().to_string();
        let DeValue::Table(table) = value.get_ref() else {
            return Err(format!("{name} is not a table"));
        };
        let mut fields = BTreeMap::new();
        for (key, value) in table {
            let key = key.get_ref().to_string();
            let DeValue::String(text) = value.get_ref() else {
                return Err(format!("{name}.{key} is not a string"));
            };
            fields.insert(key, text.to_string());
        }
        tables.insert(name, fields);
    }
    Ok(tables)
}

/// `tables` as TOML, in the order given, each field a basic string.
pub fn write<'a>(tables: impl IntoIterator<Item = (&'a str, Vec<(&'a str, &'a str)>)>) -> String {
    let mut out = String::new();
    for (name, fields) in tables {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push('[');
        out.push_str(&key(name));
        out.push_str("]\n");
        for (key, value) in fields {
            out.push_str(key);
            out.push_str(" = ");
            out.push_str(&quote(value));
            out.push('\n');
        }
    }
    out
}

/// A name as a bare key when it can be one, else quoted.
fn key(name: &str) -> String {
    if !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        name.to_owned()
    } else {
        quote(name)
    }
}

fn quote(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::{read, write};

    #[test]
    fn what_is_written_reads_back_whatever_the_characters() {
        let odd = "a \"quote\", a \\ and a\ttab\nand é";
        let text = write([("odd name.x", vec![("field", odd)])]);

        let tables = read(&text).expect("TOML");

        assert_eq!(tables["odd name.x"]["field"], odd);
    }
}
