//! Typed readers for TOML values: each records a problem naming what was expected.

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::super::model::Value;
use super::{Loader, Source};

impl Loader<'_> {
    pub(super) fn table<'v>(
        &mut self,
        source: &Source,
        name: &str,
        value: &'v Spanned<DeValue<'v>>,
    ) -> Option<&'v DeTable<'v>> {
        if let DeValue::Table(table) = value.get_ref() {
            return Some(table);
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be a table, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    pub(super) fn string(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<String> {
        if let DeValue::String(text) = value.get_ref() {
            return Some(text.to_string());
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be a string, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    pub(super) fn boolean(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<bool> {
        if let DeValue::Boolean(flag) = value.get_ref() {
            return Some(*flag);
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be true or false, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    pub(super) fn height(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
    ) -> Option<u32> {
        if let DeValue::Integer(int) = value.get_ref()
            && let Ok(height) = u32::from_str_radix(int.as_str(), int.radix())
        {
            return Some(height);
        }
        self.problem(
            source.place(value.span()),
            format!(
                "`{name}` must be a height in pixels, not {}",
                describe(value.get_ref())
            ),
        );
        None
    }

    pub(super) fn choice<T>(
        &mut self,
        source: &Source,
        name: &str,
        value: &Spanned<DeValue<'_>>,
        expected: &str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let text = self.string(source, name, value)?;
        let parsed = parse(&text);
        if parsed.is_none() {
            self.problem(
                source.place(value.span()),
                format!("`{name}` is `{text}`: expected {expected}"),
            );
        }
        parsed
    }
}

/// `{ unset = true }`, and nothing else in the table.
pub(super) fn is_unset_marker(table: &DeTable<'_>) -> bool {
    table.len() == 1
        && table
            .iter()
            .all(|(k, v)| k.get_ref() == "unset" && matches!(v.get_ref(), DeValue::Boolean(true)))
}

/// A scalar TOML value, or what it was instead.
pub(super) fn scalar(value: &DeValue<'_>) -> Result<Value, &'static str> {
    match value {
        DeValue::String(text) => Ok(Value::String(text.to_string())),
        DeValue::Integer(int) => i64::from_str_radix(int.as_str(), int.radix())
            .map(Value::Integer)
            .map_err(|_| "an integer out of range"),
        DeValue::Float(float) => float
            .as_str()
            .parse()
            .map(Value::Float)
            .map_err(|_| "a float out of range"),
        DeValue::Boolean(flag) => Ok(Value::Boolean(*flag)),
        other => Err(describe(other)),
    }
}

fn describe(value: &DeValue<'_>) -> &'static str {
    match value {
        DeValue::String(_) => "a string",
        DeValue::Integer(_) => "an integer",
        DeValue::Float(_) => "a float",
        DeValue::Boolean(_) => "a boolean",
        DeValue::Datetime(_) => "a datetime",
        DeValue::Array(_) => "an array",
        DeValue::Table(_) => "a table",
    }
}
